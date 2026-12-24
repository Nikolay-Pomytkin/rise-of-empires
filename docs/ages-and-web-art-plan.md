# Plan: more ages, and art that loads only when it's needed

Status: in progress. Built so far: the texture memory readout in the debug
window (part of A0), units and wonders loaded on demand (A1.1), terrain,
trees and peaks loaded by the map's climates (A1.3), and rival cultures loaded
as they come near explored ground (A1.4; biomes still load with the map).
In the browser, unit sheets stay at 8 bits with a palette each, which does
there what steps 3 and 4 of A2 were for (`docs/texture-shrinking.md`).

Part B's framework is built, in a changed shape (December 2026): Rise of
Nations' eight ages (Ancient, Classical | Medieval, Gunpowder |
Enlightenment, Industrial | Modern, Information) in four eras of two, so
antiquity opens and today's art is the Middle Ages' look; an advance needs three
of the four current-age Library tracks; storage per age; Library lines to VIII and
the city buildings' to IV; unit tiers per era that promote the units a player
has; oil (a sixth resource, from the Industrial Age) instead of coal; the
Castle, the Market with caravans, and roads per era; opponents that climb every
age. Era art lookups fall back to today's art, and an era's art loads only while
it is in play. What remains of Part B is the art for the other three eras (B5)
and new wonders for the later ages. The sections below are the plan as first
written (three eras, seven ages); README.md and AGENTS.md describe what was
built.

Two pieces of work that depend on each other. The ages are grouped into three
eras, each with its own look for buildings, units, citizens and roads, as Rise
of Nations does. That roughly triples the art, and the web build can't absorb
more art the way it loads it today. So the art loading comes first, or at least
alongside.

## Where we are (measured December 2026)

The download isn't the problem. The memory is: a PNG is decoded to 4 bytes a
pixel on the GPU, so 191 MB of PNGs become about 1.7 GB of textures.

| Art | Files on disk | Decoded (RGBA8) | When it loads |
|---|---|---|---|
| Unit sheets, not citizens (9 units × animations × 3 layers) | 103 MB | ~840 MB | At startup, all of it |
| Citizen sheets, per culture | ~18 MB | ~228 MB | Per culture in the match |
| Buildings, per culture | ~8 MB | ~40 MB | Per culture in the match |
| Terrain (7 textures, 1440²) | 16 MB | 58 MB | At startup, all biomes |
| Trees and mountains, all biomes | 6 MB | 20 MB | At startup |
| Portraits | 5 MB | 18 MB | At startup |

A two-culture match therefore holds about 1.4 GB of textures, and every match
holds the 840 MB of soldiers, ships and siege engines from the first second,
long before anyone trains one. On a laptop's integrated GPU or a phone, that is
what crashes a WebGL tab or makes it stutter.

More detail from the measurements:

- **Every unit sheet has three full RGBA layers**: `base`, a grey `team` layer
  (only its brightness is used), and a `silhouette` layer. Each is a third of the
  memory.
- **Frames are padded to the largest frame** of an animation. Trimming each frame
  to its contents would leave about 66% of the area (samples: cavalry attack 56%,
  warship sail 75%).
- **Art is drawn at `density` 3** (3 texels per world pixel). The camera zooms
  from 0.5 to 3.0. On a normal screen (device pixel ratio 1) the closest zoom
  needs 2 texels per world pixel, and the default zoom needs 1. Without mipmaps
  the extra resolution costs memory and makes zoomed-out sprites shimmer.
- **What already works**: each culture's buildings and citizens load only for a
  match that has that culture, and are let go after (`load_match_cultures`).
  Unit sheets drop their CPU copy once uploaded (`drawn_only`). Asset URLs are
  content-hashed, so browsers can cache them forever.

## Part A: load art when it's needed, and make each texture smaller

### A0. Measure first (small)

- The F3 readout shows the textures loaded and their decoded size, by group
  (units, cultures, terrain, ages).
- A browser benchmark (Playwright, like the screenshot runs) starts a match,
  plays for a set time with an army and records memory and frame time. This is
  the before-and-after number for everything below.

### A1. Load by need (no art changes)

Each rule is presentation only and reads the snapshot or the map, like
`load_match_cultures` does today. While an image is on its way the client draws
what it would anyway when art is missing: a stand-in, or the previous look.

1. **Units by type.** A unit's sheets load when one first appears in a snapshot,
   or earlier, when its trainer is laid out or the unit is queued. Training takes
   seconds, enough time to fetch it. A rival's unit that appears out of nowhere
   (one landing from the sea) is fetched on sight. The early game then holds
   citizens only, instead of 840 MB of armies. This is the biggest single win.
2. **Animations by need.** `row` loads with a finished dockyard, `attack` with
   the first fight or attack order. Idle and walk come first.
3. **Terrain by the map's biomes.** The map is generated before the match starts
   (the settings screen previews it), so the client knows which biomes it has.
   It loads those terrain textures, trees and mountains, and nothing else.
   A two-biome map skips 2 of 7 terrain textures (17 MB) and a third of the
   trees and mountains.
4. **By what the player has seen (fog of war).** Fog is presentation already, so
   loading by it leaks nothing.
   - *Rival cultures*: your own culture's art loads before the match. A rival
     culture's buildings and citizens (about 270 MB decoded) load when one of
     that culture's buildings or units first comes near your explored area,
     with a margin of some tiles so it arrives before it's in view. On a big
     islands map you may never meet some empires at all.
   - *Biomes*: a biome's terrain texture loads when ground of that biome is
     first explored, or comes within a margin of the explored area. Until then
     the land is black or dim anyway, and `stand_in` draws it from the temperate
     textures if the real one is late.
   - "Reveal map" (F3), the end-of-match reveal and spectating load everything.
   - The match-start wait (`MatchArtLoading`) then covers only your culture and
     the terrain around your start.
   - Honest size of the gain: terrain is small (8 MB a texture). The rival
     cultures are the part of this that matters.
5. **Let go of what's no longer used.** A unit type nobody has any more, and an
   age look no player is still in, are dropped (all handles released) after a
   delay, so a quick retrain doesn't fetch it again.

### A2. Smaller textures (art pipeline and renderer)

Worked out in more detail, with what each step changes and its risks, in
`docs/texture-shrinking.md`. In order of value for effort:

1. **Trim and pack frames** (`tools/art/`). Each frame cropped to its contents
   and packed into the sheet, with its own offset, which Bevy's
   `TextureAtlasLayout` already supports. Saves about a third of every sheet.
   The anchor moves with the frame offset, so units stay put.
2. **A resolution tier for the device.** The pipeline writes each sheet at
   density 3 (as now) and at density 2. The browser picks the density 2 tier
   when `devicePixelRatio` is below about 1.5. That takes 56% off on most
   laptops, with no visible change at any zoom. Add mipmaps to both tiers, which
   cost a third more but fix shimmer when zoomed out.
3. **Fewer layers.** Draw units with a sprite material that takes:
   - `base` (RGBA);
   - `team` as one channel (R8) instead of four;
   - the silhouette made in the shader from `base`'s alpha (a flat tint, with
     the rim darkened by sampling the alpha around it), instead of its own layer.

   That is 5 bytes a pixel instead of 12, and two draws fewer per unit. Needs an
   art sign-off that the shader silhouette reads as well as the rendered one.
4. **GPU texture compression** (BC7 on desktops; ASTC or ETC2 on phones), as KTX2
   files written by the pipeline, one set per format. The client picks by the
   formats WebGL reports. About 4× smaller in memory again. This is the most
   work and the most quality risk (crisp edges, team colours), so it comes last,
   after a prototype on one unit.

### What it adds up to

Rough decoded footprint of one culture's citizen sheets:

| Step | Size |
|---|---|
| Today | ~228 MB |
| Trimmed frames | ~150 MB |
| Plus team as R8 and silhouette in the shader | ~63 MB |
| Plus density 2 tier (normal screens) | ~28 MB |
| Plus BC7 or ASTC | ~7–14 MB |

Across a match, early game, the total would go from about 1.4 GB to well under
100 MB before compression. Armies add back only the units actually fielded. That
leaves room for age looks and unit tiers.

## Part B: three eras, seven ages

### B1. The shape

The art comes in three sets, *eras*, and each era spans two or three ages. All
ages of an era share its look; the advance into a new era is the one that
changes how everything looks, which makes it an event.

Two ways to lay it out:

| | Option 1: from the Middle Ages on (recommended) | Option 2: antiquity to gunpowder |
|---|---|---|
| Era I | **Medieval**, today's art: Dark, Feudal, Castle | **Ancient**, new art: Ancient, Classical |
| Era II | **Renaissance**: Gunpowder, Enlightenment | **Medieval**, today's art: Feudal, Castle (Dark renamed) |
| Era III | **Industrial**: Industrial, Imperial (names to settle) | **Gunpowder**: Gunpowder, Enlightenment |
| Opens on | Finished art | New art, which every match then opens on |
| Hardest part | Industrial era: a sixth resource (coal), steam and rifles | An Ancient era good enough to be every match's first impression |

Option 1 is recommended: today's art stays the opening, which every match sees,
and the eras that only longer matches reach can arrive one piece at a time.
Option 2 keeps the whole game before industry (no new resource), at the price of
redoing the most-seen art first. The rest of this plan assumes Option 1; Option
2 changes only which era is new.

Seven ages, population cap rising 30, 60, 90 | 120, 150 | 180, 200. Prices and
times are for balancing with `headless_sim` and computer opponents; seven ages
need the early ones quicker or matches longer, and that is a balance decision.

### B2. What each era brings

Each unit line has one look per era: the upgrade to the next era's tier is the
moment it changes. Draft, for discussion:

| Line (today) | Era I, Medieval | Era II, Renaissance | Era III, Industrial |
|---|---|---|---|
| Infantry | Spearman | Pikeman | Line infantry (bayonets) |
| Archer | Archer | Arquebusier | Rifleman |
| Cavalry | Cavalry | Cuirassier | Lancer |
| Mounted archer | Mounted archer | Dragoon | Mounted rifles |
| Scout | Scout | Explorer | Outrider |
| Siege | Catapult, Trebuchet | Bombard | Field gun |
| Warship | Galley | Galleon | Steam frigate |
| Fishing boat | Fishing boat | Fishing ketch | Steam trawler |
| Citizen, scholar | Today's | Renaissance dress | Industrial dress |

Buildings: the same thirteen types, with a look per era and culture. For example,
the town center goes from a timber hall, to a stone town hall with a clock
tower, to a brick civic hall. A mine gets a winding tower, and a lumber camp a
steam sawmill. Farms keep their five crop stages in each era.

New in each era:
- **Era I**: the Castle (shoots, pushes borders, garrisons), in the Castle Age.
- **Era II**: the Market and caravans (gold from trade between your cities);
  Library lines continue.
- **Era III**: coal, a sixth resource from new map nodes, worked at a colliery,
  which industrial units and buildings cost. That touches storage, the snapshot,
  the protocol, the AI and the map, so it is the largest single system here.

Roads have a surface per era: dirt and gravel, cobbles, paved with kerbs.

### B3. Systems

1. **Eras in the data.** `AgeDef` gets an `era` (1–3). Art names add the era
   after the culture (`town_center_asian_era2`); a missing era falls back to the
   one before, as a missing biome falls back to the plain sprite. So the game
   plays through all seven ages from the first step, in Era I looks, and art
   replaces the fallbacks as it is made.
2. **Computer opponents advance ages.** They don't today, at all. `decide`
   needs an advance goal, timed by difficulty and temperament.
3. **Storage per age.** A town center holds 500 food, and the Castle Age already
   costs 800. An age raises storage itself (an `effects` list on `AgeDef`, like a
   tech's), so prices can climb without anyone getting stuck.
4. **Unit tiers.** A unit type has a tier per era in `units.roe` (id, name, era,
   stats). A tech, `UnitUpgrade { unit, tier }`, researched at the unit's
   building once its era is reached, promotes every one you have. Each player's
   tier per unit type is sim state: hashed and in the snapshot, so the client
   draws the right sheet. Snapshot types change, so `PROTOCOL_VERSION` goes up
   and replay checkpoints are regenerated.
5. **Library lines** go to level VII, one per age.
6. **Coal** (Era III), as above.
7. **The wiki** picks up ages, tiers and techs from the data; unit pages gain a
   tier table, and building pages a look per era.

### B4. Looks, loading and memory

- A player's look follows their era (from `current_age`, already in every
  snapshot). Presentation only: no determinism or protocol cost.
- Advancing into a new era changes every building of that player at once, as in
  Rise of Nations. A captured city takes its captor's look.
- An era's art starts loading when anyone queues the advance into it (an
  advance takes about a minute), and the old look stays until it has arrived.
  An era no player is in any more is let go.
- A match holds only the eras its players are in, for the cultures you have met
  (A1.4), for the unit types fielded (A1.1). Usually that is one era, two at a
  transition. Part A is what makes this affordable: without it, three eras of
  everything would be far past what a browser tab can hold.

### B5. How much art

| | Today | With three eras |
|---|---|---|
| Building models (13 types × 3 cultures) | 39 | 117, plus farm stages (5 × 3 × 3 = 45) |
| Citizen sets (one per culture) | 3 | 9 |
| Unit models | 9 | about 25 |
| Portraits | about 60 | about 160 |
| Road surfaces | 1 | 3 (shader only) |

All of it comes from `tools/art/`. To keep this from being three times the
modelling:
- In `models.py`, an era is a set of parameters on the existing models where it
  can be (materials: thatch → tile → slate, timber → stone → brick; trims, roof
  shapes, chimneys), with new models only where the shape must change (a
  colliery, a steam sawmill).
- A client test that checks every building has art per culture checks Era I
  complete and later eras fall back cleanly, so incomplete eras never break a
  build.
- One pipeline run renders every era, at both density tiers (A2.2).

## Order of work

Each step leaves the game playable and shippable.

1. **Part A loading** (A0, A1): measuring, units by type, terrain by biome,
   rival cultures by fog, letting go. No art changes. Alongside: **B3.2**, the
   AI advances ages.
2. **A2.1 and A2.2**: trimmed frames and a density 2 tier. One pipeline run.
3. **The era framework, with no new art** (B3.1, B3.3–B3.5): seven ages as data,
   storage per age, unit tiers with Era I looks, Library lines to VII, roads per
   era (shader only), era loading. The whole game plays through seven ages and
   can be balanced.
4. **The Castle** (Era I).
5. **A2.3**: the unit sprite material (fewer layers), before the unit count
   triples.
6. **Era II art**: landmark buildings (town center, library, barracks), then the
   unit tiers, then citizens, then the remaining buildings. Then the Market.
7. **Coal, then Era III art**, in the same order.
8. **A2.4**: GPU compression, once a prototype looks right.

## Decisions needed

1. Option 1 (today's art opens, then Renaissance and Industrial) or Option 2
   (Ancient opens, then today's Medieval, then Gunpowder)?
2. Seven ages (3 + 2 + 2), or another split (2 + 2 + 2, or 3 + 3 + 2)?
3. Unit upgrades promote units you already have (Rise of Nations), or only new
   ones?
4. Citizens per era as well, or keep one citizen look per culture to save the
   most expensive art?
5. Which devices to aim for on the web: desktop browsers only, or phones and
   tablets as well? Phones decide whether A2.4 (ASTC/ETC2) is needed.
6. Should a rival's art load before you've seen them (no pop-in, more memory) or
   on approach (less memory, a late appearance possible)? The plan loads on
   approach, with a margin.
