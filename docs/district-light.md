# Lighting and occupied buildings

This branch is a visual study. It leaves the simulation, replay format, building placement, unit speeds and server protocol at 0.8.0. A normal game starts with the study off.

## Review in the client

Run `cargo run --locked -p client`. In a game F6 toggles the study, starting at 16:48. F7 fixes the light one hour later. F8 runs or holds a 60-second day. F9 toggles the lamps. These keys and the clock affect the local renderer only.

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

Run these from the workspace root with Blender on the path. These scripts use the production meshes, projection and bench addresses. They write only the files in the study directory.

```sh
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/sunlight.py -- client/assets/sunlight
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/readers.py -- client/assets/sunlight
cargo test --locked -p client render::sunlight
```

The light baker also accepts individual sprite keys after the output directory. It traces visible mesh surfaces and projects shadows onto the ground at seven angles. A separate overhead sample provides contact shading. Each building packs the surface above two sets of four ground channels. Trees need only the ground channels. Load these PNGs as linear RGBA8. Keep all four channels, even RGB where alpha is zero. The atlas crop includes the longest shadow and a three-texel gutter. Rebuild the client after changing the JSON registration files.

Only dockyards have a fourth row. A mirrored camera traces the pier from below. The shader breaks up this image with crossing waves, then the shoreline covers it. The waterline mesh on a moving boat carries the smoothed direction and speed of its displayed position in a mesh tag. A stop lets the foam subside. A discontinuity or loss of visibility clears the wake.

The reader sheets are colour textures. Pass `asian` or `mediterranean` after the output directory to bake one. Each sheet holds six seats and 288 poses in an 18 × 16 grid of 80 × 96 texels. Each person is positioned relative to the existing university anchor. The game keeps the original occupancy sprite until the matching sheet loads and for other university styles. Changing the number of occupied seats leaves the other readers on their own clocks.

Team masks, selection rings, occlusion silhouettes and health bars use a Bevy sprite material extension. It keeps their original RGB blend and reduces map alpha by their visible coverage. Ordinary scenery and fog painted over them restore alpha. The final grade can then retain some of the original colour on player markings without brightening similarly coloured plaster or roof tiles. Lamps share this signal. The HUD is drawn separately.

## Scope and limits

- The 25 maps cover nine medieval Asian looks, ten medieval Mediterranean looks including all four dock orientations, three temperate trees and three desert palms. Both sets include Small and Large Cities. The Asian temple adds a small moving plume above its incense tripod. Other architecture receives the world colour grade without local lighting.
- The ground treatment covers temperate fields, dry coastal soil, beaches and unsealed roads. The new date palms are regular tree assets, visible with F6 off too. Their foliage comes from `flora.py`. Rebuild the tree sprites through the normal art pipeline and their shadows with the light baker after changing the geometry.
- The dockyard's decorative vessel remains part of its sprite. Moving hulls make short wakes, with no persistent trail or fluid simulation. The clock blends baked directions. Strong low sunlight can leave paired shadow edges, and some original highlights remain fixed.
- F6 off is the control in the same client. Native measurements were display-limited. Profile a dense forest, crowded late game and WebGL2 separately before choosing defaults.
