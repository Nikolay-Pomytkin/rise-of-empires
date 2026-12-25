# How the game renders and what to test next

The browser game uses **WebGL2**. The [district lighting update](https://github.com/Nikolay-Pomytkin/rise-of-empires/pull/155) changed how Bevy draws the world while keeping the existing browser backend. WebGPU is a proposed experiment. The [visual roadmap](visual-roadmap.md) pairs the next round of settlement animation with browser performance testing.

## How a frame comes together

The game uses a fixed isometric camera and a 2.5D art pipeline. Artists build 3D models in Blender. The game draws their rendered images as sprites and uses GPU shaders to change how the world looks as the match progresses.

Consider a temple at sunset.

1. **In Blender**, the [lighting baker](../tools/art/blender/sunlight.py) traces the temple's surfaces and its ground shadow at seven sun angles. It also records contact shade, visible lamps and the light that spills around them. These values share a texture with a measured position relative to the building.
2. **In Bevy**, the [match clock](../client/src/render/sunlight/clock.rs) gives every building the same time of day. Pausing stops the sun and seeking through a replay restores the light for that tick. Each ten-minute cycle gives seven minutes to daylight and one minute each to dusk, night and dawn.
3. **On the GPU**, the [lighting shader](../client/assets/shaders/sunlight.wesl) blends nearby shadow directions, shades the sunlit surfaces and brings up the lamps as daylight fades. At night only the contact shadow remains. The temple keeps its original sprite throughout.
4. **Across the whole map**, the [colour grade](../client/assets/shaders/grade.wesl) shifts the scene toward warm sunset or cool night. Bevy records where team colours, silhouettes, health bars, selection rings and lights remain visible so they keep more of their colour. The HUD is drawn separately.

This gives the world moving light without tracing every building's geometry each frame. The fixed camera makes the baked data reusable. The trade-offs are most visible at low sun angles, where two shadow edges can overlap. Some highlights stay fixed, and a building's ground shadow cannot follow the shape of a neighbouring roof.

## What the visual update added

| Area | How it works |
| --- | --- |
| Buildings and terrain | 279 building maps and 27 tree and mountain maps cover all three biomes. Ground shaders vary grass, sand, snow and wet shorelines. |
| Local lights | Paper screens, glass, lanterns and furnaces emit light where the model exposes them. Modern electric lights are cooler and steadier than flames. |
| Water | Waves catch sunlight and break over shallow water. Ripples scatter the baked reflections of dockyards and their lamps. Hulls displace water as they move and the trail bends through turns. |
| Occupied buildings | Each occupied university seat gets an independently timed reader. The original still stays visible until the matching sheet loads. |
| Player identification | Visible team markings retain colour through the evening grade. Scenery and fog can still cover them. |
| Fog of war | A single quad reads the same visibility texture as the minimap. Clouds drift on match time. Atlas uses a compass rose, graticule and engraved lines along the exploration frontier. Shroud uses one still noise sample. |
| Move confirmation | Two sprites per click show the centre and either a ripple or four compass points. They last 0.55 seconds, including for orders into fog. |

The [coast field](../client/src/render/terrain.rs) packs land coverage, depth, exposure to open water and seabed variation into one linear RGBA texture at one texel per tile. The GPU samples it once in each terrain pass. The [water](../client/assets/shaders/water.wesl) and [beach](../client/assets/shaders/land.wesl) shaders use the same wave phase, so a crest meets the wet sand on the same match tick. Grass lies over sand and sand over water, and a tile of a layer is left out where the one over it hides all of it. How far the shader may draw an edge in is in `GRASS_RETREATS` and `SAND_RETREATS`. Narrow inlets have less foam. The CPU places small clusters of reeds and stone once when it builds the terrain. [Watch the harbour in motion](coastlines.webp).

The map and clouds draw from a shared 256×256 procedural texture. Their patterns contain no information about hidden geography. Exploration and current sight have separate channels. Only tiles newly explored at the frontier stamp the decorative distance field. Loading a save or changing replay perspectives resets it. Test the initial camera with much of the screen covered as well as a busy late game. Compare the three styles at a fixed resolution before allowing automatic resolution changes.

See [native captures, settings and bake instructions](district-light.md) for examples.

## Where performance can change

The native and browser clients share Bevy rendering code. The [build configuration](../client/Cargo.toml) uses WebGL2 with a single-threaded Wasm build in the browser. On desktop [one thread works out a frame while another draws the last one](../client/src/threads.rs). Native graphics APIs depend on the platform and device. A smooth Metal capture on a Mac tells us little about a crowded WebGL2 match.

Units are the largest part of the texture memory. The website and the desktop packages hold their sheets [at 8 bits with a palette each](../client/src/render/sheets.rs) and copy the parts that the units in view are drawn from into [one texture](../client/src/render/sheets/album.rs), so all units share one material. A build in a checkout holds the originals in full colour. A page has a single thread for the match, its picture and the decoding of unit sheets, so [each frame decodes only for as long as it can spare](../client/src/render/decoding.rs). [Workers unpack every other picture](../client/src/render/pictures.rs) beside it.

The [lighting renderer](../client/src/render/sunlight.rs) usually draws one extra rectangle for a building's ground shadow and one for its surfaces. A dockyard adds a reflection. A tree adds a shadow. Each occupied seat adds a sprite. Matching buildings share materials, and unused maps and reader sheets can leave memory as styles and occupants change. [Alike things are drawn in one go](../client/src/render/batches.rs) where nothing between them overlaps them, so soldiers standing apart take three draws together: their shadows, their bodies and their team colours. Counting rectangles alone cannot tell us the number of GPU draw calls or how many pixels are shaded repeatedly. [Health bars](../client/src/render/health_bar.rs) all share two draws, one for the tracks and one for what fills them, and a unit whose bar doesn't show has none.

Most of a late match looks the same from one frame to the next, and what hasn't changed isn't worked out again. The [fog](../client/src/fog.rs) goes by squares of 32 tiles: a tick works out the ones that some viewer came into, left or moved in, and sends the graphics card those. The materials follow the sun in steps of a hundredth of an hour. In the browser, meshes [keep their bindings](../client/src/render/bindings.rs) for as long as the buffers behind them stay the same, and WebGL [isn't told again](../client/src/render/repeats.js) what it knows already. `node --test scripts/test-web-repeats.mjs` checks that everything is still drawn the same.

The browser defaults to **Auto** map resolution. The [scaler](../client/src/render/auto_scale.rs) aims for 30 FPS and tests whether drawing fewer pixels helps. Actual frame rates can go higher or lower, and the frame limit is a separate setting. Native play defaults to **Sharp**. The [map resolution pass](../client/src/render/resolution.rs) keeps the interface at display resolution even when the map softens. The map is drawn [in one pass, straight into its picture](../client/src/render/passes.rs), where the engine would take two passes and a copy.

## Proposed browser investigation

**Keep the 2.5D art pipeline. Measure WebGL2 first.** The full lighting update still needs browser frame-time, memory and transfer measurements in demanding matches.

1. **Record repeatable scenes.** Use a crowded late-game city, a dense forest and a fleet. Hold the device, browser, match state, camera path, zoom and output resolution constant. Repeat each run with Auto resolution and record the actual map resolution.
2. **Separate the costs.** Compare the moving cycle with steady afternoon light at the same hour. Switching off the cycle keeps lighting at 16:48 when ground effects are enabled. Turning both settings off also removes scenery effects, so that comparison measures the combined cost. For a lighting-only control, keep scenery fixed and isolate the lighting passes in a test build.
3. **Find the bottleneck.** Record median and 95th-percentile frame times, missed frames, CPU time, GPU timings where available, draw calls and texture memory where measurable. Compare cold and warm downloads against the [packaging budgets](packaging.md). Check all eight team colours in motion at dusk and night.
4. **Test focused improvements.** If dense forests are expensive, try simplifying distant tree shadows. If reducing resolution barely changes frame time, investigate simulation work, sprite updates and draw submission before sacrificing sharpness.
5. **Compare a WebGPU prototype.** Use the same scenes and art, first with equivalent effects. Then test one change aimed at a measured bottleneck. Candidates include GPU visibility checks, sprite batching and animation, compute-based particles, lighting, water and atmosphere.

Choose a preferred browser backend only after comparing frame pacing, visual quality, startup reliability, device support and maintenance cost. If WebGPU earns a default path, test WebGL2 fallback on devices where WebGPU is unavailable. A backend change alone carries no performance guarantee.
