# Visual overhaul roadmap

**Next up is living settlements, alongside WebGL2 performance testing.** Keep the miniature proportions, natural materials and readable silhouettes. Judge motion at normal gameplay zoom and use it to show what a settlement is doing.

## Merged

- [x] [Units and movement](https://github.com/Nikolay-Pomytkin/rise-of-empires/pull/153) — updated anatomy, animations, movement speed and team colours. See the [unit review](miniatures.md).
- [x] [Buildings and city growth](https://github.com/Nikolay-Pomytkin/rise-of-empires/pull/154) — distinct building silhouettes and three city sizes on 5×5 lots.
- [x] [Day and night](https://github.com/Nikolay-Pomytkin/rise-of-empires/pull/155) — moving sun, shadows, local lights, reflections and animated scholars. See the [native captures and lighting notes](district-light.md).

## 1. Living settlements

Use the occupied university benches as a model. Tie activity to existing game state wherever possible so players can tell when a building is busy.

- [ ] Animate horses grazing and shifting around stable paddocks.
- [ ] Turn waterwheels, vary furnace glow and add smoke to chimneys.
- [ ] Bring markets to life with vendors, customers and moving awnings.
- [ ] Show training activity at barracks while units are in production.
- [ ] Give flags, banners and vegetation a common wind direction with varied timing.
- [ ] Show construction progress through distinct visual stages.

## 2. Late-era cultural identity

Industrial and Modern temples already retain their cultural identity. Extend that distinction to the European, Mediterranean and Asian versions of the following buildings through the Information Age.

- [ ] Small, Large and Major Cities
- [ ] Markets
- [ ] Libraries
- [ ] Universities

Compare each set side by side at gameplay zoom. Keep the building's function recognizable across cultures and check that portraits, lighting and occupied seats still match the architecture.

## 3. Terrain and environment

- [ ] Blend roads, courtyards and surrounding terrain more naturally.
- [ ] Break up repeated square foundations with entrance paths and worn ground.
- [ ] Add variety to forests, rocks, grass and shorelines.
- [ ] Explore seasonal atmosphere, including rain and snowfall.

## 4. Visual feedback and polish

- [ ] Refine construction and destruction animations.
- [ ] Make impact effects more expressive.
- [ ] Improve selection, movement and command indicators.
- [ ] Smooth out camera movement and zoom transitions.

## 5. Interface

- [ ] Bring menus and technology screens into the same visual style as the world.
- [ ] Update the HUD, minimap and portraits while preserving readability.

## WebGL2 checks alongside the art work

See [How the game renders and what to test next](rendering-overview.md) for the current 2.5D pipeline, the cost of lighting and the proposed WebGPU comparison.

- [ ] Record a baseline before adding settlement animations. Use a crowded late-game city, a dense forest and a fleet. Repeat the same camera path and resolution with lighting off, steady afternoon light and the moving sun.
- [ ] Compare median and 95th-percentile frame times, missed frames and peak graphics memory where measurable. Repeat with automatic resolution scaling.
- [ ] Test team colours, silhouettes, selection rings and health bars at dusk and at night while units move through fog, gates and trees.
- [ ] Measure actual compressed transfers from a cold start through a full match, then repeat with a warm cache. Keep the [packaging budgets](packaging.md) of 400 MB of compressed web downloads and 10 GB per installed native application.
