# Five medieval figures

![Asian, European and Mediterranean citizens beside a scout and a merchant](medieval-people.webp)

The turntable samples 16 headings with one pose per heading. Each frame holds for 145 ms for inspection. Use the game to judge timing at actual movement speeds.

## Review in Bevy

![Daylight capture from the game with three citizens, a scout and a merchant in front of the barracks and stable](medieval-people-game.png)

The front row shows the Asian, European and Mediterranean citizens, the scout and the merchant from left to right. The builders by the barracks use the saw and hammer.

Run `cargo run --locked -p client -- --miniatures=people` or open `/play/?miniatures=people` in the web build. The [street controls](miniatures.md) apply. Try **1** for daylight, **R** to let the travellers stop and start again and **L** for quarter speed. **Space** freezes a pose. Two builders keep working during a rest. Follow the merchant's stick and a citizen's feet through the turn. The scout can overtake the other figures.

The street stages a snapshot with three players and uses the game’s asset loading, tier selection, movement speeds and sprite playback. The route ignores collisions and the scene accepts no orders. For a repeatable pair of stills at normal and close zoom, run

```sh
cargo run --locked -p client -- --dev-capture medieval_people target/people.png 1280x720
```

For the lineup above use the first shot at a window size of `584x256` on a 2× display.

In a skirmish, advance to the Medieval Age with a Chinese, British or Roman empire for the Asian, European or Mediterranean citizen respectively. Try a move followed by a build order, then gathering and crossing water. Upgrade the scout to tier two. The merchant uses the same costume in Antiquity and the Medieval Age. Check the selection portraits as well as the figures on the ground.

Each figure has one land movement clip. The manifest still calls it `walk`. The three citizens jog, the scout covers more ground per stride and the merchant walks under load. Travel distance selects one of 16 poses in one of 16 headings. Road bonuses change the cadence of the same clip. The remaining actions use eight headings. No simulation speed, order, upgrade or pathfinding rules change.

## Rebuild the game assets

From the workspace root with Blender, Pillow and NumPy installed, run

```bash
subjects=(citizen citizen_asian citizen_mediterranean scout merchant
          portrait:citizen portrait:citizen_asian portrait:citizen_mediterranean
          portrait:scout portrait:merchant)
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/render_all.py -- target/people-game "${subjects[@]}"
python3 tools/art/post.py target/people-game --only "${subjects[@]}"
python3 -m unittest discover -s tools/art -p 'test_miniature*.py'
cargo test --locked -p client miniatures::
cargo test --locked -p client render::art::tests::
```

The game bake instances one posed rig across a four-by-two grid for each colour, team mask and shadow pass. Movement has two grids per pose. The packer separates the headings before cropping each clip and keeps its anchor common to all three output layers. The raw grids stay in the build directory. The game loads the usual PNG sheets and portraits.

## Rebuild the interactive study

Use Blender with Cycles and Python with Pillow and WebP support. From the repository root run

```sh
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/people_study.py -- target/people all check
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/people_study.py -- target/people all
python3 tools/art/people_review.py target/people target/people.html docs/medieval-people.webp
```

Open `target/people.html` directly. The file embeds the images and needs no server. Omit the last argument to keep the checked-in animation unchanged. For a quick costume check replace `all` in the second command with `scout merchant proof`. The other subjects are `control`, `asian`, `european` and `mediterranean`. Rebuild all six subjects before packing a complete review.

### Optional side-by-side comparison

To include **Before / after**, give the packer a separate directory of original study renders from commit `aba72ea`. Keep the two sets separate when rendering. To generate the original set from Git history without changing the checkout, run

```sh
mkdir -p target/first-study
git archive aba72ea tools/art/blender | tar -x -C target/first-study
blender -b --factory-startup --python-exit-code 1 -P target/first-study/tools/art/blender/people_study.py -- target/first-study/raw all
python3 tools/art/people_review.py target/people target/people.html --previous target/first-study/raw
```

This view plays the two merchant versions at 2.8 tiles/s. They start on the same heel strike, then separate because their stride distances differ. Use the view menu to inspect each costume with the same camera and cycle phase. The comparison includes the change in studio lighting. The client lighting is unchanged.

## What to inspect

- **Compare runs** holds clothing, body, speed and stride constant. Switch between side, approach and rear. Try quarter speed or pause and scrub. Watch the left hand at its highest point, the upper body's rotation, and the heel recovering beneath the hip.
- **Five figures** uses the base speeds in `assets/data/units.roe`. Watch the three citizens share a job silhouette across distinct clothing. Compare the scout's light load and trailing cape with the merchant's grounded staff, high frame and moving kettle. Check recognition from the rear in silhouette.
- **Street** uses the existing grass, barracks and stable for scale. Arrival shows a plant, a two-second switch to work or rest, and a restart. The crowd tests overlap. The study approximates team colour, depth, shadow and dusk in a canvas. It does not exercise Bevy materials, collision, road speeds or network interpolation.
- **Detail** shows the uncropped standing and travelling poses. Inspect the collar, layered shoulder wrap, hands, belt and pack straps.

| Figure | Base tiles/s | Tiles per two steps | Intended motion |
| --- | ---: | ---: | --- |
| Citizens | 3.5 | 2.25 | Shared work jog |
| Scout | 5.5 | 3.30 | Forward lean, quick contact, longer flight |
| Merchant | 2.8 | 1.68 | Continuous foot support, stick planted with the opposite foot |

The merchant takes 200 steps per minute to maintain game speed with the shorter stride. The two feet briefly share the load. Check whether the quicker cadence reads as hurried. The pack settles after the shoulders, and the stick runs through the opening in the curled fingers. The long hems and the shoulder straps need inspection at extreme angles. Arrival switches clips on the plant without a bespoke braking animation. The turntable tests silhouettes and does not simulate steering.

## Motion source and checks

The control keeps the earlier hand-authored curves. The new performance uses [CMU Motion Capture Database](https://mocap.cs.cmu.edu/) subject 09, run 09_01. The [database FAQ](https://mocap.cs.cmu.edu/faqs.php) permits copying, modification and redistribution. The joint angles and coordinate conversion are recorded in `tools/art/blender/stride_study.py`. The arms, torso and recovery use measured channels. The legs use inverse kinematics through ground contact, and the merchant has separate foot and hand paths. No capture download is needed to run the study.

> The data used in this project was obtained from mocap.cs.cmu.edu.
> The database was created with funding from NSF EIA-0196217.

The Blender check evaluates 320 poses per performance, including between sampled frames. It rejects ground penetration, knee extension below the bend threshold and more than 0.001 tile of drift at a planted heel, ball or toe. It also checks citizen mesh repeatability after changing actions, plus the merchant's hand and stick tip over 64 samples. Every merchant pose must have a pivot on the ground. The other runners must have a flight phase. Those checks cannot judge how natural a performance looks.

The standalone HTML uses studio renders. The in-game sprites use the map camera and lighting. Check how well the hand poses, cape, staff and team colours survive at play size. Training icons and the remaining unit looks are outside this pass.
