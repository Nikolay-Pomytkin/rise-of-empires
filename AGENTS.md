# AGENTS

## Project overview

Rise RTS is a real-time strategy game. Gameplay lives in a deterministic Rust simulation. The client is Bevy 0.17 and ships natively and as WebAssembly. There is no second renderer.

## Repository layout

- `shared/`: IDs, commands, resources, snapshots, map generation (`map.rs`). No Bevy.
- `sim/`: Fixed-tick simulation, `SimRuntime`, optional `wasm_api`.
- `protocol/`: Multiplayer wire protocol: lobby and match messages, snapshot deltas. No Bevy, no I/O. The match server lives in its own repository (`rise-of-empires-server`) and depends on `shared`, `sim` and `protocol` from this one.
- `client/`: Bevy client. Reads snapshots, sends commands. Runs the sim itself in single-player; in multiplayer it shows the snapshots a server sends (`client/src/net.rs`).
- `tools/`: `headless_sim` and `replay_runner`.
- `assets/`: sim data embedded at compile time (`assets/data/empires/*.roe`, `assets/data/units.roe`, `assets/data/buildings.roe`, `assets/data/techs.roe`) and replay fixtures. The generated art manifest (`art.roe`) lives in `client/assets/data/`.

`docs/web-client-migration.md` records the retired TypeScript/Pixi direction. Do not add a Pixi or TypeScript gameplay path.

## Dependency direction

`shared ← sim ← client`, and `shared ← protocol`. The sim crate must not depend on the client, and `protocol` uses `sim` only in its tests. Render entities are not authoritative. Do not advance the sim from the render frame rate. Do not replace `SimRuntime::{init, enqueue_commands, step, get_snapshot}`.

## Build and run

- Native: `cargo run -p client`
- Faster native iteration: `cargo run -p client --features dev` (never for release or WASM)
- Browser: `cd client && trunk serve`
- Production WASM: `cd client && trunk build --release` → `client/dist/`
- Website (landing page at `/`, game at `/play/`): `bash scripts/build-site.sh` → `client/dist/`. This is what Cloudflare Pages serves.
- Desktop release build: `cargo build -p client --profile native-release`; packaging and publishing run in `.github/workflows/release.yml` on a `v*` tag (`scripts/release.sh`).
- Headless: `cargo run -p tools --bin headless_sim -- <ticks> <seed> [commands.ron] [--ai <0-7>] [--difficulty <easy|medium|hard>] [--map <islands|east-west|north-south|open>]`
- Replay: `cargo run -p tools --bin replay_runner -- <replay.ron>`

## Testing

- `cargo test --workspace`
- CI also runs `cargo fmt --all -- --check`, `cargo build -p client`, and `scripts/build-site.sh`, and checks the landing page and that `client/dist/play` contains the Bevy wasm artifact.
- On a push to `main`, once all of that passes, CI deploys `client/dist` to Cloudflare Pages (the `deploy-site` job). Cloudflare builds only the previews of other branches itself; see `docs/packaging.md`.

## Best practices

- **Determinism first.** No wall-clock time, unseeded RNG, or unordered iteration in the sim. Movement uses the tick duration from `TickScheduler`.
- **Snapshots are the render API.** Keep a stable sim-id → visual-entity map. Interpolate. Do not copy sim components onto render entities.
- **Commands stay stamped** (tick, player, sequence, payload). A command stamped for a tick that has already run is dropped, so stamp for a future tick.
- **Data-driven content.** Prefer `.roe` files. Keep `shared` enums in sync.
- **Browser assets** load through Bevy's asset server (HTTP). Do not read the filesystem from WASM code. The browser build fetches each one with a hash of its contents in the URL (`client/build.rs` writes the table, `client/src/web_assets.rs` adds it), because the art manifest is compiled into the code: without it a browser can pair new code with an image it cached from an older build, and cut sprite sheets in the wrong places. So do not fetch an asset around the asset server.
- **Fog of war is presentation.** `client/src/fog.rs` decides what the local player is shown, from snapshots. It never feeds into the sim or the state hash. If a rule ever needs fog (for example "no building in unexplored land"), compute it in the sim instead. The sim already keeps its own record of what each player has seen (`Exploration` in `sim/src/systems/scouting.rs`, by the rule the client's fog uses, and part of the state hash): scouts explore by it, and a new rule that needs fog should read it too.
- **Computer opponents act through commands.** `sim/src/systems/ai.rs` reads the world and queues stamped commands for the next tick, like a player would. It must not write to components or player state directly, and it must not use wall-clock time. Its only source of chance is each opponent's own generator (`Dice`), seeded from the match seed and the player id; never the shared `SimRng`, and never unseeded randomness. Any state it keeps goes in `AiPlayers::fingerprint`, which the state hash includes.
- **One fixed-tick driver.** The client calls `SimRuntime::step`. Do not also run `SimPlugin` inside the Bevy app.

## Common updates

- **Art**: sprites and `client/assets/data/art.roe` are generated by `tools/art/` (Blender + Python). Don't hand-edit them; change the models or settings and re-run the pipeline. Art in a player's colour is written in layers (`{layer}` in a path): `base`, and a grey `team` layer the client tints with the player's colour (`render::team_rgb`, set per match), so there is no sprite per colour. Citizen sheets also have a `silhouette` layer, drawn over buildings and trees when a citizen is behind one (`client/src/overlays.rs`).
- **New units**: `shared/src/commands.rs` (`UnitType` and `UnitType::ALL`), one definition per variant in `assets/data/units.roe`, `sim/src/systems/production.rs` (`spawn_unit`), `client/src/presentation.rs`. Stats come only from `units.roe`. Art comes from `tools/art/` (see its README).
- **New buildings**:
  - A `BuildingType` variant (`shared/src/commands.rs`, plus `BuildingType::ALL`) and one definition in `assets/data/buildings.roe`: cost, build time, footprint, sight, work slots, placement rule. The sim enforces them and the client reads the same definitions through `SimRuntime::building_def`.
  - Its components in `spawn_building` (`sim/src/systems/production.rs`).
  - A model in `tools/art/blender/models.py` (sprite and portrait). Then re-run the art pipeline and map it in `client/src/render/art.rs` (`building_art`). A client test checks every building type has art.
- **Economy**: citizens construct (`UnderConstruction`) and work (`Workplace`) through `CitizenTask`; the systems are in `sim/src/systems/economy.rs`. Borders come from `shared/src/territory.rs`. A workplace whose `work.workers` is another unit type (a university's scholars) is worked by units inside it (`Inside`), never by citizens. Fishing boats (`Fisher`) net food and gold at fish sites (food nodes in the water); `work_system` counts both. Citizens idle for `FIND_WORK_AFTER_SECONDS` (`IdleTicks`, hashed) go to the nearest site or workplace with a free slot (`find_work_system`); without a way across water they only look on their own land (`GameMap::land_regions`).
- **Scouts and exploring**: `sim/src/systems/scouting.rs`. `exploration_system` records what every player's units and buildings see, looking only at those that moved or are new. A unit with `explores` in `units.roe` has an `Explorer`; `GameCommand::Explore` sets it exploring and any move or stop order ends that. `explore_system` then steers it: `plan` finds the tiles it can reach from which it would see something new and takes the one that shows the most for the walk; a long way is walked in stretches (`LEG`), and a place it can't get to is given up (`Explorer::skipped`). `attrition_immune` in `units.roe` spares a unit attrition (`AttritionImmune`). On the client the order is the Explore button on the command card (`Card::Orders`, hotkey E).
- **Water**: a unit's `Mobility` holds its `shared::Domain` (land, sea, or both). `sailing_system` (`sim/src/systems/naval.rs`) gives land units both while their owner has a finished dockyard; pathfinding, movement, separation and formations ask the domain instead of `is_land`. The client draws a land unit on water with its `row` animation.
- **Movement**: `sim/src/systems/movement.rs` and `pathfinding.rs`. `pathfinding_system` plans an A* path (half-tile cells; buildings other than farms block, plus terrain outside the unit's domain) whenever a `MoveTarget` changes, stored as `Path` waypoints. A unit shut in a small pocket of free cells (`hemmed_in`: among trees it cut, or beside a building laid next to it) may push past whatever stands within `ESCAPE_REACH` of where it started; the path records that (`Path::escape`) so movement allows it. `separation_system` runs after movement and pushes units closer than `UNIT_SPACING` apart (working citizens hold their spot); `formation_spots` spreads a group's move order.
- **Placement**: `GameCommand::Build` and `check_site` take the building's centre in placement grid steps of half a tile (`shared::GRID_STEPS`); convert with `grid_position`, `nearest_grid_step` and `tile_grid_step`.
- **New techs**: `assets/data/techs.roe`. A tech is researched at `researched_at` (default `Library`; that building needs `researches: true` in `buildings.roe`) and may belong to a `line`, of which the command card offers only the next level. A new kind of effect is a `TechEffect` variant (`sim/src/data/tech_data.rs`), applied in `Modifiers::apply_effect` (`sim/src/data/game_data.rs`) and hashed in `hidden_state_digest`.
- **New leaders**: a `LeaderDef` in `assets/data/empires/*.roe` and a look in `tools/art/blender/leaders.py`, then re-run the art pipeline. A client test checks that every leader has a portrait.
- **Empires and cultures**: each empire file names a `culture` (`European`, `Mediterranean` or `Asian`; see `shared::Culture`), which picks the look of that player's buildings, citizens and portraits. European art uses plain names; the others add a suffix (`town_center_asian`, `citizen_mediterranean`). A new building needs a model per culture in `tools/art/blender/models.py` (`<name>_mediterranean`, `<name>_asian`), and a client test checks that every culture has every building. Add a new empire to `EMPIRE_DATA` in `sim/src/data/empire_data.rs`.
- **Maps**: generation lives in `shared/src/map.rs` (`MapKind`, `GameMap::generate_for_players`) and must stay deterministic: integer hashing and basic float arithmetic only, no `sin`/`exp`/`powf`. Layouts depend on the player count (an islands map has one island per player). Screen east is grid (+x, -z) and screen north (+x, +z), so "east" and "north" in a layout are grid diagonals. A new map the player can pick goes in `MapKind::CHOICES`; the match settings screen previews it. The sim owns the map as the `WorldMap` resource and includes its digest in the state hash. The client reads it once per match through `SimRuntime::map()` and builds terrain meshes from it (`client/src/render/terrain.rs`); it is not sent in snapshots.
- **Match setup**: `SkirmishSetup` in `shared/src/skirmish.rs` (map, number of computer opponents, difficulty). `SimRuntime::start_skirmish` turns it into players, bases (`sim/src/scenario.rs`) and AI controllers. Replay files carry it. The client fills it in on the match settings screen (`client/src/ui/match_settings.rs`). The client also rolls a new seed for every match (`GameSetupData::seed`), before that screen previews the map; the sim never picks a seed itself. A multiplayer match has more than one human: `SkirmishSetup::extra_humans` seats them as players 2 and up, before the computer opponents, and `SimRuntime::start_match` returns every base.
- **AI behaviour**: difficulty levels are `AiProfile`s in `sim/src/systems/ai.rs`. `AiProfile::for_difficulty` is a level's plain form; `AiProfile::for_opponent` adds one opponent's temperament (pace, targets, workforce split, build order, whims, pauses), which must stay within what the level means. `decide` is a pure function of what it is given, with unit tests beside it; `sim/src/tests/ai.rs` runs whole matches.
- **Multiplayer client**: `client/src/net.rs` owns the one WebSocket (`ewebsock`, native and browser) and turns server messages into calls on `SimSession` (`start_remote`, `keyframe`, `apply_update`); the lobby screen is `client/src/ui/multiplayer.rs`. In a server-run match `SimSession::runtime` is `None`, so client code must not read the sim: the map, definitions and borders come from `SimSession::info` (`MatchInfo`), which the client works out itself in both modes, and the local player is `SimSession::player`, not player 1. Orders go through `SimSession::enqueue` either way. The default server address is `net::DEFAULT_SERVER_URL`: the hosted server in release builds, localhost in development builds, or `RISE_SERVER_URL` if set at build time. One test plays a match on a real server and is ignored by default: `RISE_TEST_SERVER=ws://127.0.0.1:8080/ws cargo test -p client -- --ignored`.
- **Developer console**: `client/src/ui/console.rs`, opened with `~` during a single-player match; it stays shut in a multiplayer one (`SimSession::remote`). A new command goes in `parse` and `submit`, with a line in `help`. One that changes the match is sent as a `GameCommand`, as `give` sends `GrantResources`; the console never writes sim state itself. A cheat must also be refused by the sim when the match has more than one human (the `Cheats` resource, from `SkirmishSetup::allows_cheats`), because a server runs whatever commands a client sends.
- **New sim state**: add it to `WorldSnapshot::compute_hash` (rendered state) or `hidden_state_digest` in `sim/src/systems/snapshot.rs` (everything else), then regenerate the checkpoint hashes in `assets/replays/`.
- **Multiplayer protocol**: messages are in `protocol/src/messages.rs`. The encoding is not self-describing, so bump `protocol::PROTOCOL_VERSION` with any change to a message or to a `shared` type one carries (`GameCommand`, the snapshot types, `SkirmishSetup`). In a multiplayer match the server runs the sim; clients send bare `GameCommand`s and the server stamps the player and the tick.
