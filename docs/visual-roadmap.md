# Visual overhaul roadmap

Keep the miniature proportions, natural materials and readable silhouettes. Judge motion at normal gameplay zoom and use it to show what a settlement is doing.

See [what could come next](ideas.md) for the broader shortlist, suggested priorities and longer-term gameplay ideas.

## Merged

- [x] [Units and movement](https://github.com/Nikolay-Pomytkin/rise-of-empires/pull/153) — updated anatomy, animations, movement speed and team colours. See the [unit review](miniatures.md).
- [x] [Buildings and city growth](https://github.com/Nikolay-Pomytkin/rise-of-empires/pull/154) — distinct building silhouettes and three city sizes on 5×5 lots.
- [x] [Day and night](https://github.com/Nikolay-Pomytkin/rise-of-empires/pull/155) — moving sun, shadows, local lights, reflections and animated scholars. See the [native captures and lighting notes](district-light.md).
- [x] [Settlement activity, fog of war and move orders](https://github.com/Nikolay-Pomytkin/rise-of-empires/pull/156) — occupied buildings, cloud cover at the frontier and compass feedback.

## 1. Living settlements

Use the occupied university benches as a model. Tie activity to existing game state wherever possible so players can tell when a building is busy.

- [x] Animate horses grazing and shifting around stable paddocks.
- [x] Turn waterwheels, vary furnace glow and add smoke to chimneys.
- [x] Bring markets to life with vendors, customers and moving awnings.
- [x] Show training activity at barracks while units are in production.
- [x] Carry gusts through freestanding flags, banners and tree canopies.
- [x] Show construction progress through distinct visual stages.

[Watch the district in motion](living-settlements.webp). The 41 animated building looks include seven stables, six mills, eight smelters, twelve markets and eight barracks. Only your own barracks signal the production queue. Switch off **Scenery and building effects** for the still versions.

### Wind and construction

[Watch the entrance flags](flag-wind.webp) in a native client capture at 20 ticks per second. Folds and embroidered bands ripple inside the cloth. The outer edge stays fixed so the flags never distort the roof, well or paving behind them. The same gust moves through the [treetops along the street](settlement-wind.webp). Scenery controls the wind. Pausing holds the pose.

[Watch a barracks go up](construction.webp) in an accelerated native capture. The foundation gives way to a timber frame around 25% and full scaffolding around 55%. The scaffold and its shadow fade together from 72%. The surrounding road appears on completion. These stages show actual progress with Scenery on or off. Walls and gates keep their own construction treatment.

To inspect both at normal gameplay zoom, run from the repository root in a debug build. The native `--dev-capture` runner renders to an image without opening a window. It still needs a working graphics backend. The optional final `WIDTHxHEIGHT` sets the logical layout size. The PNG uses one pixel per point by default, independent of the monitor. Set `ROE_CAPTURE_SCALE=2` for a double-resolution PNG with the same layout.

```bash
ROE_SCENERY=1 ROE_HOUR=14.7 ROE_CAPTURE_TICK=17 cargo run -p client -- --dev-capture breeze target/breeze.png
ROE_SCENERY=1 ROE_HOUR=14.7 cargo run -p client -- --dev-capture worksites target/worksites.png
```

The second view compares four barracks at 12%, 42%, 76% and completion. Omit `ROE_SCENERY` for a still comparison or set `ROE_HOUR=22` to check the team colours after dark.

### Building damage and collapse

Compare the [European keep](destruction/keep.webp) and the [industrial Asian city](destruction/city.webp). These staged native captures show 69%, 43% and 19% health, followed by destruction. Look for smoke at 75% health, fire at 50% and spreading fire at 25%. Repairs reverse the stages.

The walls give way first, followed by the roof. The building's own artwork and team paint break apart together. A little fire survives in the wreckage. Rubble clears after eight seconds or when a visible replacement overlaps it. It never blocks movement or building placement. A cancelled construction site still fades away.

## 2. Late-era cultural identity

European, Mediterranean and Asian cities, temples, markets, libraries and universities now keep their regional architecture through the Information Age.

- [x] Small, Large and Major Cities
- [x] Markets
- [x] Libraries
- [x] Universities

The comparisons below use the same camera at gameplay zoom.

### Growing cities

The city grows around two approach streets, a fountain and a pair of flags on a 5×5 lot. The European station hall becomes a rooftop winter garden. The Mediterranean district keeps its arcades below terraced apartments. In the Asian district, the tiled shops stay on the street as glass towers rise behind them.

The native comparisons use the same camera at gameplay zoom. Four, five and nine distinct neighbouring building types trigger the three sizes. Enlightenment uses Industrial artwork but only unlocks Large Cities. The Major tier unlocks in the Industrial Age. Information Age keeps Modern artwork.

| Era | Culture | Small | Large | Major |
| --- | --- | --- | --- | --- |
| Industrial | European | [Day](landscape/skylines/small-industrial-european-day.webp) · [Night](landscape/skylines/small-industrial-european-night.webp) | [Day](landscape/skylines/large-industrial-european-day.webp) · [Night](landscape/skylines/large-industrial-european-night.webp) | [Day](landscape/skylines/industrial-european-day.webp) · [Night](landscape/skylines/industrial-european-night.webp) |
| Industrial | Mediterranean | [Day](landscape/skylines/small-industrial-mediterranean-day.webp) · [Night](landscape/skylines/small-industrial-mediterranean-night.webp) | [Day](landscape/skylines/large-industrial-mediterranean-day.webp) · [Night](landscape/skylines/large-industrial-mediterranean-night.webp) | [Day](landscape/skylines/industrial-mediterranean-day.webp) · [Night](landscape/skylines/industrial-mediterranean-night.webp) |
| Industrial | Asian | [Day](landscape/skylines/small-industrial-asian-day.webp) · [Night](landscape/skylines/small-industrial-asian-night.webp) | [Day](landscape/skylines/large-industrial-asian-day.webp) · [Night](landscape/skylines/large-industrial-asian-night.webp) | [Day](landscape/skylines/industrial-asian-day.webp) · [Night](landscape/skylines/industrial-asian-night.webp) |
| Modern | European | [Day](landscape/skylines/small-modern-european-day.webp) · [Night](landscape/skylines/small-modern-european-night.webp) | [Day](landscape/skylines/large-modern-european-day.webp) · [Night](landscape/skylines/large-modern-european-night.webp) | [Day](landscape/skylines/modern-european-day.webp) · [Night](landscape/skylines/modern-european-night.webp) |
| Modern | Mediterranean | [Day](landscape/skylines/small-modern-mediterranean-day.webp) · [Night](landscape/skylines/small-modern-mediterranean-night.webp) | [Day](landscape/skylines/large-modern-mediterranean-day.webp) · [Night](landscape/skylines/large-modern-mediterranean-night.webp) | [Day](landscape/skylines/modern-mediterranean-day.webp) · [Night](landscape/skylines/modern-mediterranean-night.webp) |
| Modern | Asian | [Day](landscape/skylines/small-modern-asian-day.webp) · [Night](landscape/skylines/small-modern-asian-night.webp) | [Day](landscape/skylines/large-modern-asian-day.webp) · [Night](landscape/skylines/large-modern-asian-night.webp) | [Day](landscape/skylines/modern-asian-day.webp) · [Night](landscape/skylines/modern-asian-night.webp) |

### Regional markets

Each market keeps its 3×3 lot. The European glass hall and shopping arcade retain their original designs. Mediterranean traders move from a terracotta fruit exchange to a curved pavilion with a juice counter. Asian shopkeepers sell under lanterns, then beneath a rooftop noodle sign.

Day and night use the same native camera at gameplay zoom. Trade shows one 5.6-second exchange up close with **Scenery and building effects** enabled.

| Culture | Industrial | Modern |
| --- | --- | --- |
| European | [Day](landscape/markets/industrial-european-day.webp) · [Night](landscape/markets/industrial-european-night.webp) · [Trade](landscape/markets/industrial-european-move.webp) | [Day](landscape/markets/modern-european-day.webp) · [Night](landscape/markets/modern-european-night.webp) · [Trade](landscape/markets/modern-european-move.webp) |
| Mediterranean | [Day](landscape/markets/industrial-mediterranean-day.webp) · [Night](landscape/markets/industrial-mediterranean-night.webp) · [Trade](landscape/markets/industrial-mediterranean-move.webp) | [Day](landscape/markets/modern-mediterranean-day.webp) · [Night](landscape/markets/modern-mediterranean-night.webp) · [Trade](landscape/markets/modern-mediterranean-move.webp) |
| Asian | [Day](landscape/markets/industrial-asian-day.webp) · [Night](landscape/markets/industrial-asian-night.webp) · [Trade](landscape/markets/industrial-asian-move.webp) | [Day](landscape/markets/modern-asian-day.webp) · [Night](landscape/markets/modern-asian-night.webp) · [Trade](landscape/markets/modern-asian-move.webp) |

### Regional libraries

Each library opens onto the street. Two wings of shelves frame a desk on the same 3×3 lot. The European library keeps an open book as its copper dome gives way to a sawtooth roof and a garden terrace. The Mediterranean library keeps a sea atlas beneath a brass armillary sphere and later a tilted sundial. The Asian library displays an illustrated handscroll, first under tiled eaves and then under a skylight and layered roofs.

These native captures use the same camera and road. The first row shows the previous building that all three cultures shared in each era.

| Library | Industrial | Modern |
| --- | --- | --- |
| Previous | [Day](landscape/libraries/industrial-original-day.webp) · [Night](landscape/libraries/industrial-original-night.webp) | [Day](landscape/libraries/modern-original-day.webp) · [Night](landscape/libraries/modern-original-night.webp) |
| European | [Day](landscape/libraries/industrial-european-day.webp) · [Night](landscape/libraries/industrial-european-night.webp) | [Day](landscape/libraries/modern-european-day.webp) · [Night](landscape/libraries/modern-european-night.webp) |
| Mediterranean | [Day](landscape/libraries/industrial-mediterranean-day.webp) · [Night](landscape/libraries/industrial-mediterranean-night.webp) | [Day](landscape/libraries/modern-mediterranean-day.webp) · [Night](landscape/libraries/modern-mediterranean-night.webp) |
| Asian | [Day](landscape/libraries/industrial-asian-day.webp) · [Night](landscape/libraries/industrial-asian-night.webp) | [Day](landscape/libraries/modern-asian-day.webp) · [Night](landscape/libraries/modern-asian-night.webp) |

### Regional universities

The European observatory trades its brass telescope for a radio dish. The Mediterranean palm house becomes a marine institute under a wave-shaped roof. The Asian engineering college moves its tower clock into an open timber frame.

Each campus leaves the lecture court open to the street. The native recordings add one scholar every 0.6 seconds for comparison. In a match, the university's actual occupancy determines which seats fill. The previous designs were shared across cultures.

| Campus | Industrial | Modern |
| --- | --- | --- |
| Previous | [Day](landscape/universities/industrial-original-day.webp) · [Night](landscape/universities/industrial-original-night.webp) · [Empty](landscape/universities/industrial-original-empty.webp) | [Day](landscape/universities/modern-original-day.webp) · [Night](landscape/universities/modern-original-night.webp) · [Empty](landscape/universities/modern-original-empty.webp) |
| European | [Day](landscape/universities/industrial-european-day.webp) · [Night](landscape/universities/industrial-european-night.webp) · [Empty](landscape/universities/industrial-european-empty.webp) · [Fill benches](landscape/universities/industrial-european-class.webp) | [Day](landscape/universities/modern-european-day.webp) · [Night](landscape/universities/modern-european-night.webp) · [Empty](landscape/universities/modern-european-empty.webp) · [Fill benches](landscape/universities/modern-european-class.webp) |
| Mediterranean | [Day](landscape/universities/industrial-mediterranean-day.webp) · [Night](landscape/universities/industrial-mediterranean-night.webp) · [Empty](landscape/universities/industrial-mediterranean-empty.webp) · [Fill benches](landscape/universities/industrial-mediterranean-class.webp) | [Day](landscape/universities/modern-mediterranean-day.webp) · [Night](landscape/universities/modern-mediterranean-night.webp) · [Empty](landscape/universities/modern-mediterranean-empty.webp) · [Fill benches](landscape/universities/modern-mediterranean-class.webp) |
| Asian | [Day](landscape/universities/industrial-asian-day.webp) · [Night](landscape/universities/industrial-asian-night.webp) · [Empty](landscape/universities/industrial-asian-empty.webp) · [Fill benches](landscape/universities/industrial-asian-class.webp) | [Day](landscape/universities/modern-asian-day.webp) · [Night](landscape/universities/modern-asian-night.webp) · [Empty](landscape/universities/modern-asian-empty.webp) · [Fill benches](landscape/universities/modern-asian-class.webp) |

## 3. Terrain and environment

- [x] Blend roads, courtyards and surrounding terrain more naturally.
- [x] Break up repeated square foundations with entrance paths and worn ground.
- [x] Add Riverlands, Inland Sea and Twin Bays with Inland, Waterside and Random openings on all six layouts.
- [x] Give open water, harbours and shorelines distinct colour, light and motion.
- [x] Shape winter snow into drifts with patches of exposed meadow.
- [x] Rebuild temperate and winter mountain ranges and space inland details at least three tiles apart.
- [x] Vary grove shapes and the positions of starting forests and mountain ranges.
- [x] Give rivers damp banks, gravel bars and reed beds that fade into the coast.
- [ ] Explore seasonal atmosphere, including rain and snowfall.

### Streets and country lanes

Follow the street from the city to the temple on the right. Then follow the lane past the farm at the bottom left. The same lots and trade route appear in each native capture.

| Era | In town | In the countryside |
| --- | --- | --- |
| [Antiquity](landscape/streets-antiquity.webp) | Sandstone slabs inset in earth | Worn earth with wheel tracks |
| [Medieval](landscape/streets-medieval.webp) | Staggered stone setts and a pale kerb | Packed earth and grit |
| [Industrial](landscape/streets-industrial.webp) | Continuous herringbone brick with slim stone edging | Crushed gravel |
| [Modern](landscape/streets-modern.webp) | Asphalt, sidewalks, broken centre lines and marked crossings | Narrow unmarked asphalt with gravel shoulders |

Major buildings get paving along their full route to the city. Farms, lumber camps, mines, oil wells and intercity trade use country lanes. On a shared stretch the paved street wins. The landowner sets the era, with Antiquity outside all borders.

Roads follow the tile grid with straight sides and flat ends. A small radius softens the corners where the paving and kerb turn. The fill beside each building follows its walls independently. Dirt and gravel keep a softer edge.

Industrial brick and Modern asphalt run through connected forecourts. Stone landings fill the space between the street and the buildings. Modern streets have broken lines on straight sections and crosswalks on selected junction approaches. Kerbs open where country lanes connect.

Paving follows the entire road ring around each finished major building. Buildings that touch share a road around the outside of the block. Open ground beyond the rings stays clear. Rural lanes follow the perimeter only as far as the nearest reachable entrance, with worn ground on the remaining sides. All road tiles retain their normal speed bonus.

#### Reproduce the captures

Run a native debug build from the repository root. Each command saves an overview and a second image with `_close` in the filename.

```sh
ROE_SCENERY=1 ROE_HOUR=14.35 ROE_ERA=medieval cargo run -p client -- --dev-capture streets target/streets.png
ROE_SCENERY=1 ROE_HOUR=14.35 cargo run -p client -- --dev-capture streets_ai target/streets-ai.png
```

For the first scene, set `ROE_ERA` to `antiquity`, `medieval`, `industrial` or `modern` and `ROE_BIOME` to `temperate`, `winter` or `desert`. Set `ROE_HOUR=22` to check night lighting. The second scene runs a Hard opponent for four minutes and freezes its town. Set `ROE_CAPTURE_TICK` to inspect another point in that match.

### Building foundations

Compare the medieval Asian court [before](landscape/lots-before-medieval-civic-asia.webp) and [after](landscape/lots-medieval-civic-asia.webp). The temple steps meet a planted stone border, and the university has a compass set into the paving below the benches. The library on the right keeps the earlier stone terrace.

- The earlier [Small, Large and Major Cities study](landscape/lots-modern-cities-euro.webp) shows how the entrance fits a five-tile lot. Follow the mosaic from the street toward the fountain. The two sides of the entrance grow with the city.
- [Fields, granary and mill](landscape/lots-antiquity-fields-med.webp) show the transition from a track to a paved street. The field bank stays put as the crops change.
- [Barracks, castle and workshop](landscape/lots-medieval-yards-euro.webp) use worn ground, masonry footings and a timber loading edge.
- [Industrial harbour at dusk](landscape/lots-dusk-industrial-port-med.webp) shows how the loading edge meets the street. Check the boats, lamps and reflections on the opposite side.

These are native client captures with staged lots. The city comparison places all three growth stages together for inspection. Gameplay determines growth from age and distinct building types.

### Inland landscapes

[First thaw](landscape/first-thaw.webp) and [temperate foothills](landscape/temperate.webp) show the ridges in the native client at the same zoom. Snow recedes around exposed rock and tree roots. The forest floor darkens near trunks and loose stones gather at the foot of the slopes.

Groves now curve around small clearings and break into uneven groups. Compare an Inland opening with [a Waterside start on Twin Bays](landscape/twin-bays.webp) using seed 7 and four players. In a new match, look for one foothill inside the dashed city circle and five peaks just outside it. The solid empire border should enclose all six. Check for room to build a nine-worker lumber camp and a twelve-worker mine inside the city circle, plus a dockyard on a Waterside start. The tutorial keeps its familiar landmarks.

### Water and coastlines

Follow the current from [the confluence on Riverlands](landscape/confluence.webp) to the sea. Upstream, reeds grow in clumps beside shallow gravel shelves. The banks turn sandy as the current fades into the bay. Those details reuse the coastal sprite sheet and river texture. They leave every water tile navigable.

[Watch two fishing boats pass the pier](coastlines.webp) in a staged native capture at 20 ticks per second. The boat heading into the shallows stops. Watch its wake disperse while the other boat sails on. The sea catches more light on the sunward faces of the waves. Foam runs up the beach and the sand stays dark briefly as the water retreats.

For stills, run these commands from the repository root. The first shows a desert harbour and the second shows a temperate coast at gameplay zoom. Set `ROE_HOUR=22` to check the lamp reflection. Omit `ROE_SCENERY` to compare the cheaper surface without surf, seabed light patterns or shore details.

```bash
ROE_SCENERY=1 ROE_HOUR=14.7 cargo run -p client -- --dev-capture waterfront target/harbour.png 1152x738
ROE_SCENERY=1 ROE_HOUR=13.5 cargo run -p client -- --dev-capture army_afloat target/bay.png 1152x738
```

## 4. Visual feedback and polish

- [ ] Refine construction and destruction animations.
- [x] Make impact effects more expressive.
- [x] Offer Clouds, Atlas and Shroud in the same match and compare move feedback with Ripple and Compass.
- [x] Preview box selection, right-click actions and attack targets. [Review order indicators and warnings](commands/README.md).
- [x] Ease keyboard and edge panning, and zoom smoothly around the pointer.

### Ranged combat

Watch the [medieval siege](combat/siege.webp), [modern field guns](combat/modern.webp) and [naval exchange](combat/naval.webp). These are staged native captures at 15 fps. The first two show the difference between a heavy impact and a volley of small hits. In the third, follow the smoke from the gun and the ring of foam left beside the other ship.

The simulation still applies damage at the strike. The visual impact follows the projectile's flight. Discharge and impact each require sight of their own endpoint. A pause freezes both.

### Compare the options in Settings

These native captures use the same staged scouting route. Kyoto and the far end have current sight. The darker ground connecting them has been explored. The thin gold line marks the national border. The minimap and visibility rules stay the same in all three shots.

**Clouds** follow the match clock and pause with it. [Watch the drift at four times normal speed](fog/cloud-motion.webp).

![Blue-grey clouds at the edge of a scouted coast](fog/clouds.webp)

**Atlas** draws an engraved frontier and compass rose on paper. The grid and compass are decorative and reveal nothing about unseen terrain.

![A chart around the same scouting route](fog/atlas.webp)

**Shroud** keeps the background still and dark with a warm fade at the frontier.

![A dark shroud around the same scouting route](fog/shroud.webp)

The **Move marker** comparison shows **Ripple** on the left and **Compass** on the right at normal speed. The centre stays at the destination while the outer marks move. Both fade after 0.55 seconds. In a match only the selected style plays.

![An expanding gold ring and four converging compass points](fog/move-markers.webp)

## 5. Interface

- [ ] Bring menus and technology screens into the same visual style as the world.
- [x] Bring resources, the leader, limits, goals and the pause clock into one top bar.
- [x] Give the lower HUD's room to the menu, with names and prices on its buttons, and keep the selection to a small box.
- [ ] Review the minimap separately.

[Medieval town with the Crown bar](hud/crown.webp) · [Modern economy at 1024 pixels](hud/crown-modern.webp) · [Two rows at 150% UI scale](hud/crown-compact.webp)

## WebGL2 checks alongside the art work

See [How the game renders and what to test next](rendering-overview.md) for the current 2.5D pipeline, the cost of lighting and the proposed WebGPU comparison.

- [ ] Record a baseline before adding settlement animations. Use a crowded late-game city, a dense forest and a fleet. Repeat the same camera path and resolution with lighting off, steady afternoon light and the moving sun.
- [ ] Compare median and 95th-percentile frame times, missed frames and peak graphics memory where measurable. Repeat with automatic resolution scaling.
- [ ] Test team colours, silhouettes, selection rings and health bars at dusk and at night while units move through fog, gates and trees.
- [ ] Measure actual compressed transfers from a cold start through a full match, then repeat with a warm cache. Keep the [packaging budgets](packaging.md) of 400 MB of compressed web downloads and 10 GB per installed native application.
