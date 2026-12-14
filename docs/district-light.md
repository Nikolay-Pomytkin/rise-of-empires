# Lighting and occupied buildings

This branch is a visual study. It leaves the simulation, replay format, building placement, unit speeds and server protocol at 0.8.0. A normal game starts with the study off.

## Review in the client

Run `cargo run --locked -p client`. In a game F6 toggles the study. F7 fixes the light one hour later. F8 runs or holds a 60-second day. F9 toggles the lamps. These keys and the clock affect the local renderer only.

For repeatable native images, the existing debug capture command writes both a map shot and a closer view. Use a different output stem for each run.

```sh
ROE_SCENERY=1 cargo run --locked -p client -- --dev-capture courtyard /tmp/control.png 1280x800
ROE_SCENERY=1 ROE_HOUR=16.8 cargo run --locked -p client -- --dev-capture courtyard /tmp/afternoon.png 1280x800
ROE_SCENERY=1 ROE_HOUR=18.6 cargo run --locked -p client -- --dev-capture courtyard /tmp/dusk.png 1280x800
ROE_SCENERY=1 ROE_HOUR=18.6 ROE_NO_LAMPS=1 cargo run --locked -p client -- --dev-capture courtyard /tmp/unlit.png 1280x800
ROE_SCENERY=1 ROE_HOUR=12 cargo run --locked -p client -- --dev-capture army_afloat /tmp/harbor.png 1280x800
```

Hours are decimals. 16.8 means 16:48 and 18.6 means 18:36. The courtyard is a staged medieval district with a Large City and five occupied seats. The harbor uses the existing island capture. No demo entry point, video recorder or benchmark harness ships with this branch.

## Art

Run these from the workspace root with Blender on the path. These scripts use the production meshes, projection and bench addresses. They write only the files in the study directory.

```sh
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/sunlight.py -- client/assets/sunlight
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/readers.py -- client/assets/sunlight
cargo test --locked -p client render::sunlight
```

The light baker also accepts individual sprite keys after the output directory. It traces visible mesh surfaces and projects shadows onto the ground at seven angles. A separate overhead sample provides contact shading. Each building packs the surface above two sets of four ground channels. Trees need only the ground channels. Load these PNGs as linear RGBA8. Keep all four channels, even RGB where alpha is zero. The atlas crop includes the longest shadow and a three-texel gutter. Rebuild the client after changing the JSON registration files.

The reader sheet is a colour texture. Six seats share 288 poses in an 18 × 16 grid of 80 × 96 texels. Each person is positioned relative to the existing university anchor. The game keeps the original occupancy sprite until the sheet loads. Changing the number of occupied seats leaves the other readers on their own clocks.

## Scope and limits

- The light maps cover nine medieval Asian looks, including Small and Large Cities, and three temperate trees. The temple adds a small moving plume above its incense tripod. Other architecture receives the world colour grade without local lighting.
- The ground treatment covers temperate fields, beaches and unsealed roads. Rowboats and ships get a surface effect behind sand. The dockyard's decorative vessel remains part of its sprite.
- The clock blends baked directions. Strong low sunlight can leave paired shadow edges, and some original highlights remain fixed. The material uses the map target's alpha to preserve emission under the final grade. Check fog, occlusion, team colours and reduced resolution before extending this technique.
- F6 off is the control in the same client. Native measurements were display-limited. Profile a dense forest, crowded late game and WebGL2 separately before choosing defaults.
