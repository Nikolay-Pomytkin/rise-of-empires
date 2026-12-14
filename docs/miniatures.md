# Miniature street review

Run `cargo run --locked -p client -- --miniatures` from the workspace root.
For a wider view with nine copies of the block, use `--miniatures=crowd`.
For the [five figures](medieval-people.md) together, use `--miniatures=people`.
The three views in the web build are `/play/?miniatures`,
`/play/?miniatures=crowd` and `/play/?miniatures=people`. With Trunk serving the client directly, omit
`/play` from the path. Close the window or remove the query and reload
to leave the study.

The review uses the normal map renderer, sprites, team layers and animation
playback. A fixed snapshot places the buildings and citizens on open ground.
The default view moves three citizens around the block and leaves three standing.
The people view adds other cultures, two builders, a scout and a merchant.
There are no orders, AI, saved preferences, match reports or network sessions.
The field camp and stone lanes are exclusive to this review. Ordinary
matches on this branch use the drum tower, stable and new citizen for
the corresponding Asian medieval looks. Lighting starts off outside
the review. The two barracks share their footprint and simulation ID.

| Control | Effect |
| --- | --- |
| B | Switch between the paired field tents and the permanent drum tower |
| 1 / 2 / 3 | Daylight, fixed dusk, or a 45-second day |
| [ / ] | Switch to the cycle and move the sun by an hour |
| Space | Pause or resume the movement and the sun |
| R | Stop or restart the runners while idle animation and lighting continue |
| L | Toggle quarter speed |
| WASD or arrow keys | Pan |
| Scroll / F | Zoom / reset the camera |
| H | Hide or restore the review controls |

## What to look for

1. Follow a runner along the near side, then around the corner. Use quarter
   speed to check the landing, the weight moving over the planted leg and
   the lift of the trailing heel. Compare the elbows with the opposing legs.
   Press R in mid-stride and watch the runner settle onto the ground.
   The straight sections and turns use the same ground speed of 3.5 tiles
   per second.
2. Zoom out until the people are small. Try identifying the barracks on
   the left and the stable on the right by their outlines. Check whether
   the shared woodwork and blue team details still link them. Use B
   to compare the open camp kitchen with the raised drum gallery at
   exactly the same scale.
3. Pause, then switch between daylight and dusk. Look for light on the
   ground beside the actual lanterns, readable blue cloth and separation
   between people and buildings. Advance the sun with the bracket keys
   to check morning and evening without waiting through a whole day.
4. Repeat in the wider view. It draws 18 buildings and 54 citizens. The
   framing uses full display resolution and disables automatic resolution
   changes. It isolates drawing cost, so a live battle needs separate testing.


## Inspect the citizen in Blender

The medieval Asian citizen uses one sculpt for the map and the portrait.
To inspect the surface before it is reduced to sprites, run this command
from the workspace root with Blender on PATH.

```bash
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/citizen_study.py -- target/miniatures/citizen.blend
```

Open `target/miniatures/citizen.blend` and press Space to play a stride
in place. Go to frame 0 for the standing pose. Frames 1 and 17 show the
right and left foot contacts. The study samples the same motion twice as
often as the map. Odd frames correspond to the 16 baked poses. Press F12
to check the current pose under studio lighting.

The file contains joint transforms and mesh shape keys. It needs no
external scripts or textures. The study uses blue for the team colour.
The game tints the jacket and hat band at runtime. For changes that should
appear in the game, edit `tools/art/blender/citizen_sculpt.py` for the
surfaces or `tools/art/blender/stride_study.py` for the running motion,
then rebuild the art. The bake does not read edits to the exported file.

## Scope and limits

The run covers 2.25 grid tiles in two steps. From the side, watch the
support leg take weight after contact. The heel rolls up onto the toe,
then the knee comes forward while the heel is still folding back. From
the front, look for the feet landing close to the centre line, the hands
coming in towards the ribs and the shoulders turning against the hips.
The jacket hem follows the hips.

The sleeve, elbow, wrist, knee and ankle use weighted mesh sections at
each bend. The finger shapes curl around the existing grip point. Their
curl is fixed across the work actions. The sculpt has no facial animation.

Each column is one of 16 poses. Each row is one of 16 headings. The rig
holds each contact point still on the road, but the game holds a single
image between poses, so some stepping is visible in slow motion. Idle
and work use the same actor with eight headings. The five figures share this playback.
Other looks keep their original timing. Fast road travel still plays the same stride faster.
This prototype has no separate sprint clip.

Run 09_01 from the [CMU Motion Capture Database](https://mocap.cs.cmu.edu/)
provides the sampled joint paths for the jog. The Blender rig adapts
them to the sculpt and solves the planted leg for the game's stride.
No capture files are needed to rebuild the art.

> The data used in this project was obtained from mocap.cs.cmu.edu.
> The database was created with funding from NSF EIA-0196217.

Buildings use Cycles for their colour pass and the usual mask and shadow
passes. In the game the images remain flat. The 45-second cycle changes
the colour grade and casts approximate ground shadows from the buildings.
The highlights and fine shadows in the baked art stay in place. Local
lights brighten the picture near each source and the ground beneath it.
The cooking fire flickers on the same clock that drives the runners.
There is no per-surface light direction or occlusion. At most 64 lamps
fit in the pass. The wider scene uses 54.

## Rebuild this art

From the game workspace root, with Blender on PATH and Pillow and NumPy
installed for Python, run the following commands. The first Blender run
checks both feet through 320 poses. The second renders the sprites.
The packing step replaces only the selected sheets, sprites, portraits
and manifest rows.

```bash
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/people_study.py -- target/miniatures asian check
subjects=(barracks_asian encampment_asian stable_asian citizen_asian
          portrait:barracks_asian portrait:stable_asian portrait:citizen_asian)
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/render_all.py -- target/miniatures/raw "${subjects[@]}"
python3 tools/art/post.py target/miniatures/raw --only "${subjects[@]}"
python3 -m unittest discover -s tools/art -p 'test_miniature_manifest.py'
cargo test --locked -p client miniatures::
```
