# Shrinking textures

Status: parked. None of the steps below is built yet. This expands part A2 of
`docs/ages-and-web-art-plan.md`.

Players have since got most of what steps 2 and 4 were for: the website and the
desktop packages ship unit sheets at 8 bits with a palette each
(`client/src/render/sheets.rs`), 3 bytes a texel for the three layers where the
figures below count 12. Steps 1 and 3 would still save their share of that. Only
a build in a checkout draws the full-colour originals, as described here.

Loading art only when a match needs it is done (#58). The next saving is making
each texture smaller. Unit and citizen sheets are most of the memory, so they
come first.

## The goal: same look, less memory

- **Native builds keep every texel of today's art.** A desktop has plenty of
  graphics memory. The two steps that would blur it (a lower-resolution set and
  GPU compression) are for the browser only.
- **Steps 1 and 2 lose nothing** (apart from the silhouette, which needs an art
  sign-off), so every build gets them.

| Step | Saves | Visible change | Where |
|---|---|---|---|
| 1. Trim frames | ~1/3 of every unit sheet | None | Everywhere |
| 2. Fewer layers | 12 → 5 bytes a texel | None (silhouette: slight, to approve) | Everywhere |
| 3. Lower-resolution set | 56% | None on a normal screen | Browser, normal (non high-DPI) screens only |
| 4. GPU compression | ~4× | Slight softening of edges and team colours | Browser only, maybe |

Rough effect on one culture's citizen sheets: ~228 MB today, ~150 MB trimmed,
~63 MB with fewer layers, ~28 MB with the lower-resolution set, ~7–14 MB
compressed.

## 1. Trim frames

Every frame of an animation is padded to the size of the largest one, so much
of every sheet is empty. Measured: trimmed frames would fill 56% (cavalry
attack) to 75% (warship sail) of today's frame. Cropping each frame to its own
contents and packing the frames tightly saves about a third, with no pixel
changed.

**What already exists.** `post.py` (`citizen_sheets`) crops each animation to
the union of its frames' bounds. The client already sets a sprite's size and
ground point whenever the animation changes (`animate_citizen` in
`presentation.rs`), and the team layer and silhouette copy both from the unit
(`overlays.rs`). So this moves from once per animation to once per frame.

**What changes.**

1. **Art pipeline** (`tools/art/post.py`, about 60–80 lines): crop each frame to
   its own alpha bounds, pack the frames into the sheet (a simple shelf
   packer), and write each frame's rectangle and ground point into `art.roe`.
2. **Client** (about 100 lines and tests): read the rectangles into the
   `TextureAtlasLayout` (Bevy takes arbitrary rects), and while animating set
   the sprite's size and anchor from the current frame, not the animation. The
   click box and health bar height keep using the idle frame. The texture
   memory readout (`ArtAssets::memory`) reads the sheet's real size.
3. **Regenerate the unit sheets.** `post.py` rebuilds from the raw Blender
   renders (`target/art/raw`), which aren't in the repo. Two options:
   - re-render the units with Blender (`tools/art/README.md`), then run the new
     `post.py`; or
   - a one-off script that re-cuts today's sheets. It loses nothing, since they
     are already final pixels. The `post.py` change still goes in, so the next
     full run gives the same result.

   Either way it is a large image change in git (about 100 MB of PNGs).

**Risks.**

- **Wobble.** A ground point rounded a pixel off makes a unit wobble as it
  animates. Add a test that each frame's anchor lands the subject at the same
  ground point, and compare screenshots before and after.
- **Sheet shape.** Packed sheets can come out in odd shapes. They must still
  fit the 2048 px texture size WebGL2 guarantees
  (`every_unit_sheet_fits_a_webgl2_texture` already checks).

## 2. Fewer layers

Each unit sheet has three full RGBA layers: `base`, a grey `team` layer, and a
`silhouette` layer (drawn when the unit is behind a building or tree). Each is
a third of the memory.

- **Team colour as one channel.** Only the team layer's brightness is used, so
  store it as one channel (R8) instead of four. No visible change.
- **The silhouette in a shader.** Draw it from `base`'s alpha: a flat tint, with
  the rim darkened by sampling the alpha around each pixel. That removes the
  third layer and two draws per unit. It could look slightly different from
  the rendered silhouette, so show a side-by-side for sign-off first.

Together: 5 bytes a texel instead of 12. Needs a sprite material for units in
place of today's three stacked sprites.

## 3. A lower-resolution set (browser, normal screens)

Art is drawn at `density` 3 (3 texels per world pixel). The camera zooms from
0.5 to 3.0. On a normal screen (device pixel ratio 1) even the closest zoom
needs 2 texels per world pixel, and the default zoom needs 1.

- The pipeline also writes each sheet at density 2.
- The browser picks that set when `devicePixelRatio` is below about 1.5. That
  saves 56%, with no visible change at any zoom on those screens.
- High-DPI screens (Retina, 4K) and native builds keep density 3.
- Add mipmaps to both sets: a third more memory, but zoomed-out sprites stop
  shimmering.

## 4. GPU texture compression (browser, last, optional)

Compressed formats stay compressed in graphics memory: BC7 on desktops, ASTC or
ETC2 on phones, written by the pipeline as KTX2 files, one set per format. The
client picks by the formats WebGL reports. About 4× smaller again.

They are lossy: crisp edges and team colours can soften. Prototype on one unit
and compare before going further. This can stay browser-only, so native keeps
exact pixels. Whether phones are a target decides whether ASTC/ETC2 is needed
at all.

## Order

1, then 3 (one pipeline run can do both), then 2 before the unit count grows
with new eras, then 4 if the browser still needs it.

## Open questions

- Re-render with Blender, or re-cut today's sheets, for step 1?
- Is the shader silhouette (step 2) good enough? Needs a side-by-side.
- Desktop browsers only, or phones too? Decides ASTC/ETC2 in step 4.
