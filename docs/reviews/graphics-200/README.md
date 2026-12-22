# Graphics review for [#200](https://github.com/Nikolay-Pomytkin/rise-of-empires/issues/200)

These are staged, windowless captures from the native Bevy client on Apple Silicon. The animations play 40 consecutive frames at 20 fps. Open an image to inspect the original capture size. The game never loads this gallery.

## Daylight

The camera and lots stay fixed across these two captures. Compare the color of the grass between buildings, the market awnings and the wheat in the lower left.

| Main at `8ab0e3e5` | This branch |
| --- | --- |
| ![Original daylight](before-noon.webp) | ![New daylight](noon.webp) |

The soil shadow now sits under the crop at every growth stage. The middle shot keeps the moving sun enabled. The right shot uses the capture tool's unlit reference mode.

| Original noon | New noon | Sun pass disabled |
| --- | --- | --- |
| ![Shadow covering mature wheat](before-noon_close.webp) | ![Wheat in daylight](noon_close.webp) | ![Reference wheat](unlit.webp) |

The same patch of ripe wheat measured **78.7 → 122.9** in the noon captures, against **121.3** in the reference. These are mean pixel values weighted by Rec. 709 luma coefficients, on a 0–255 scale. The sample is the interior of the field at x 309–452 and y 386–444 in the 1280×750 PNGs before WebP compression.

A full cycle still takes ten minutes. Daylight lasts seven minutes, with a minute each for dusk, night and dawn. Follow the windows on the right and the angle of the shadows.

| Dawn | Sunset | Night |
| --- | --- | --- |
| ![Morning light](dawn.webp) | ![Warm evening](sunset.webp) | ![Lamps after dark](night.webp) |

## Battles

### Marching

Each soldier starts at an individual point in the stride. The gait then follows distance traveled. Team cloth stays consistent across different coat shades. Both ranks are moving to the right.

![Cavalry and foot soldiers in motion](march-motion.webp)
[Inspect a still frame](march.webp)

### Falls and wrecks

The columns show a live unit, two points during its fall, and the resting pose. Foot soldiers and riders have eight fall frames in eight directions. Bodies last 4.2 seconds including the fade. Destroyed vehicles leave a darkened, smoking wreck for five seconds.

![Infantry, mounted units and a tank at four points in the sequence](losses.webp)

The left column stays alive for comparison. In this clip the three other columns lose their units on the same tick.

![Casualty sequence](fall-motion.webp)

### Armor, first-frame health bars and sound

Only the first blue tank is damaged. The clip replaces all eight units at once, then triggers a volley. Watch the first frame after replacement for stray green bars. The front plates and pennants distinguish the teams even when their hulls face the same way.

![Tank markings, health bars and volley](armour-motion.webp)

| Team identification | Tank fire |
| --- | --- |
| ![Red and blue tank markings](armour.webp) | ![Muzzle smoke at impact](firing.webp) |

The clip is silent. Tanks now use the [cannon recording](../../../client/assets/audio/cannon.mp3) on contact. The [sound test](../../../client/src/sound/scene.rs) checks that cavalry and bayonet attacks retain the clash.

### Ships

The foam breaks up around the hulls and the funnel exhaust thins as it drifts. After the destroyer is removed, its last displayed cell tilts and sinks below the waterline. The sailing ship keeps moving.

![Steam and sail in motion](fleet-motion.webp)

| Under way | Sinking |
| --- | --- |
| ![Destroyer exhaust and wakes](fleet.webp) | ![Destroyer going under](sinking.webp) |

## Armies

Rows run from Asian in blue to European in red to Mediterranean in gold. Each column keeps its role through the ages. Regional art covers both foot lines, horsemen, knights, horse archers, cuirassiers and dragoons. The ancient chariot and modern vehicles retain shared designs. The same rigs supply map sprites and portraits.

**Medieval** · Pikeman, archer, knight, horse archer. Look at the center row for the kettle helm, quilted coat, visor and plate.

![Medieval regiments](medieval.webp)

**Antiquity** · Hoplite, slinger, horseman, chariot archer

![Ancient regiments](antiquity.webp)

**Industrial** · Fusilier, rifleman, cuirassier, dragoon

![Industrial regiments](industrial.webp)

**Modern** · Infantry, machine gunner, tank, armored car

![Modern regiments](modern.webp)

## Walls and gates

Each row runs from the plain gate on the left to four fitted upgrades on the right. Compare the rail, crossbow, single barrel and twin barrels. The wall face has a coping strip, staggered joints, heavier footings and a contact shadow.

![Medieval gates](stages.webp)
![Industrial gates](stages-industrial.webp)
![Modern gates](stages-modern.webp)

On the curved wall, watch the central gatehouse. Adjacent strips end at the tower footprints and render behind the doorway, including on a short span between two gates.

![Industrial wall curving around gates](ring_face_on.webp)
[Open the full circuit](ring.webp)

## Terrain, occlusion and standings

Each biome shows all six grove layouts, three ridge variants and the remade oil seep on the right. The desert uses layered sandstone with loose rock along the base.

![Desert ridges, seep and palms](desert.webp)
![Temperate groves and oil seep](temperate.webp)
![Winter conifers](winter.webp)

The workers behind the trees keep their hats, red tunics, belts and dark trousers. The standings use light labels over a dark backing on grass. [Full HUD capture](score.webp)

| Workers behind trees | AI labels |
| --- | --- |
| ![Occluded workers alongside a visible worker](hidden.webp) | ![Medium AI labels above the minimap](standings.webp) |

## Reproduce the captures

Run from the repository root with a native debug build. The capture path does not create a game window. Set `ROE_HOUR` explicitly to exercise the sun pass. Omit it for the unlit reference. Other staged hours can be selected from 0 to 24.

```sh
mkdir -p target/review
export ROE_SCENERY=1 ROE_HOUR=12
capture() { cargo run --locked -p client -- --dev-capture "$1" "target/review/$2.png" "$3"; }
capture streets noon 1280x750
for era in antiquity medieval industrial modern; do
  ROE_ERA=$era capture regiments "$era" 1260x710
done
for biome in temperate desert winter; do
  ROE_BIOME=$biome capture groves "$biome" 1280x610
done
for era in medieval industrial modern; do
  capture "gates_row_diag_$era" "gates-$era" 1280x360
done
capture ring_curved_industrial ring 1280x750
capture army_afloat score 1440x900
capture losses losses 1250x720
capture fleet fleet 1280x500
capture march march 1280x450
capture armour armour 1280x500
export ROE_CAPTURE_SEQUENCE=1
capture losses fall-motion 1080x670
capture march march-motion 1580x410
capture fleet fleet-motion 1500x430
capture armour armour-motion 1210x510
```
