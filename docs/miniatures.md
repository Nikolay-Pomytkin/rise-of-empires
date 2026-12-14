# Unit and building review

The roster covers 53 animated looks across four eras. The scholar appears in three cultural portraits. A look is one set of map sheets, so the same unit type can have several looks. The 41 training emblems identify unit tiers across cultures.

## Inspect every look

From the repository root with Python 3 and Pillow installed, run

```sh
python3 tools/art/roster_review.py target/roster.html --check
```

Open `target/roster.html` in a browser. The file reads sheets from this checkout. The arrow buttons step through the roster. Choose an action, drag the heading slider, switch team colour or pause to advance one frame at a time. The middle figure shows the selected heading. The flanking figures show quarter turns. **Map scale** uses the manifest's density, with a nominal two screen pixels per world pixel on a 1600-pixel-wide canvas. The default enlarges each clip to inspect detail. The viewer approximates team tint and plays the clips in place. Use the game to judge displacement and occlusion.

After a site build, run the same inspection against the indexed PNGs shipped on the web.

```sh
python3 tools/art/roster_review.py target/web-roster.html --assets client/dist/play/assets --check
```

## Inspect movement in the game

| Native argument | Browser query | Scene |
| --- | --- | --- |
| `--miniatures=people` | `/play/?miniatures=people` | Three cultural variants of the citizen, a scout and a merchant |
| `--miniatures` | `/play/?miniatures` | Citizens rounding a bend beside the barracks and stable |
| `--miniatures=crowd` | `/play/?miniatures=crowd` | Nine copies of the circuit for checking crowds |

Launch with `cargo run --locked -p client -- --miniatures=people`. These scenes use game assets and a scripted route with no collision handling. The clock, jobs and camera remain independent of a normal match.

| Control | Action |
| --- | --- |
| R | Stop or resume travel. Work continues and feet settle. |
| Space | Pause the clock on the current pose. |
| L | Toggle quarter speed. |
| F | Restore the camera. |
| H | Hide or show controls. |
| WASD and scroll | Pan and zoom. |

For the original five studies and the motion source see [Medieval people](medieval-people.md).

## Check in a match

- On open ground a citizen travels 2.625 tiles per second. The same distance gives the same pose at any speed. Check the transition onto a road, a turn across the heading seam and an order to work midway through a stride.
- Pick a rider and watch a diagonal pair of hooves. When the unit embarks, only the rowing clip should remain. Siege units use the shared transport on water.
- Select two teams with similar dark clothing. Inspect the portrait, occlusion silhouette, selection ring and moving layers as the units pass behind a building. Repeat with the same unit type after an upgrade.
- Compare a fishing boat at its site with a boat under way. The crests should stay at the waterline as the hull moves.
- On a crowded shore, verify that the front rank stops and the following units settle behind it. A road or leader bonus still multiplies the base speed.

## Scope

Land travel uses one clip per look. Citizens jog, the laden merchant walks, horses trot and vehicles roll. Walking and sailing use 16 headings. Work, rowing, idle and attacks use eight. The atlas limit remains 2048 pixels per side. The packer can lower the density of a movement clip independently of the others. The largest models therefore lose some fine detail when magnified.

The movement values in `assets/data/units.roe` apply to new units and to existing units when a save is restored. A fixed trip now takes one third longer in the absence of other changes. Caravans earn the same gold per delivery and make fewer deliveries. Previous command recordings can diverge under the new rules. Multiplayer follows the simulation built into the match server.

## Review the building sets

On a PR preview, open `/play/buildings.html`. For a local copy run the following from the repository root with Python and Pillow installed.

```sh
python3 tools/art/building_review.py target/buildings.html --check
```

Open `target/buildings.html` in place. Choose a set, then use **Compare** to see one building across cultures and eras. **All buildings** returns to the set. Select a building to enlarge it and use the arrow keys to step through. The catalogue uses the actual map and HUD layers. The backgrounds, shadow cutoff and team tint approximate the game. **Game scale** uses a common zoom within each view. A building with no portrait stays in map view.

Fields have six stages including the pig pen. Docks turn through four shore orientations. Each gate alignment has five upgrade levels. Temples have a distinct model for every era and culture. The Industrial and Modern sets share their other era models across cultures. Choosing a temple also changes the owner of the matching Bevy district. Oil wells and refineries use their culture's model wherever they appear.

Use **Open district in Bevy** on the preview site for a live scene with ordinary building footprints. You can also append any suffix below to `/play/?miniatures=district-` or run `cargo run -p client --locked -- --miniatures=district-european`, substituting the desired suffix.

- Antiquity supports `european-ancient`, `mediterranean-ancient` and `asian-ancient`.
- Medieval supports `european`, `mediterranean` and `asian`.
- The later sets use `industrial` and `modern` for European districts. Prefix either with `asian-` or `mediterranean-` to see those temples.

These are staged looks. Some buildings appear earlier than you can construct them in a match. Use **K** to change the number of seated scholars, **V** for silhouettes and **H** to hide the controls. The six seated readers are shared across the university models. In a match the number of occupied seats comes from the university's current workers.

## Compare the medieval Asian district

Run `cargo run -p client --locked -- --miniatures=district` from the repository root or open `/play/?miniatures=district` on a built site. This is a scripted scene with normal terrain, roads and unit animation. The walkers follow a figure eight using their unit speeds. Two citizens work beside the barracks. The scene needs no account or match orders.

Press **Space** to pause, then **B** to switch between the new buildings and the originals without moving the camera. **V** isolates the silhouettes on a light background. It hides units and trees and cuts out soft cast shadows. **B** also works in that view. Pan with **WASD**, zoom with the wheel, reset with **F** and hide the controls with **H**.

The university starts full. Press **K** or click **Scholars** in the new colour view to empty the benches and then add one reader at a time, even when paused. This only sets the count in the review scene. In a match every university shows one seated reader per scholar inside, up to six. Scholars in training or still on the way back have no seat yet.

From left to right, the back row holds the temple, town center and library. The front row holds the barracks, stable and university. Try identifying the buildings at normal zoom with **V** before studying the details up close.

In regular matches the medieval East Asian town center uses the single gold-roofed hall and the normal 4×4 footprint. The three settlement stages below are exclusive to the district. Only this comparison loads the original sprite pairs under `client/assets/review/river/`. They and their original anchors come from `86b2de5`. Keep them fixed when rebuilding the new looks.

### Try city growth

Press **C** to cycle through three examples, or click the age and **− / +** controls to test the two conditions separately. The lot stays 5×5 from the start. The age control only changes the growth rule so you can compare the same architecture and street at every size.

- A **Small City** starts with a single-storey hall, a public well, three houses and a fruit stall.
- A **Large City** needs at least five distinct completed building types and the Medieval Age. It gains upper floors, two outlying houses, shops and a jade-roofed hall.
- A **Major City** needs nine types and the Industrial Age. The central hall rises above the taller neighbourhood and a covered gate spans the entrance.

The district opens with five types, counted once each for the owning city using the normal territory rules. The center, walls, gates and unfinished sites are excluded. Changing the count simulates other neighbours without moving anything in the shot. **B** shows the previous artwork on the same road layout.
