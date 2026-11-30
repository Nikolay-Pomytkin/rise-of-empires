# Rise RTS

A real-time strategy game. The simulation is a deterministic Rust core. The playable client is Bevy 0.17, on the desktop and in the browser through WebAssembly.

## Features

- **Deterministic simulation**: fixed tick (default 20 Hz), seeded RNG, stamped commands
- **Snapshot rendering**: the client interpolates visuals from sim snapshots and does not own game state
- **Economy**: food, wood, gold, stone, villagers, production queues
- **Browser build**: Bevy in a canvas via Trunk. Assets load over HTTP

## Project structure

```
rise/
├── shared/     # IDs, commands, resources, snapshots
├── sim/        # Deterministic simulation and SimRuntime
├── client/     # Bevy 0.17 client (native and WASM)
├── tools/      # headless_sim and replay_runner
├── assets/     # Game data (.roe) and replay fixtures
└── docs/       # Packaging notes and the retired Pixi plan
```

Dependency direction is `shared ← sim ← client`. The sim crate does not depend on the client.

## Quick start

### Prerequisites

- Rust 1.88+ via [rustup](https://rustup.rs/), with the `wasm32-unknown-unknown` target for browser builds
- [Trunk](https://trunkrs.dev/) for the browser client
- Linux desktop builds need X11/Wayland development packages (`libxkbcommon`, `libwayland`)

### Native client

```bash
cargo run -p client
```

`cargo run -p client --features dev` enables Bevy dynamic linking for faster rebuilds. Do not use that feature for release or WASM builds.

### Browser client

```bash
rustup target add wasm32-unknown-unknown
cd client
trunk serve
```

Production output:

```bash
cd client
trunk build --release
```

Files land in `client/dist/`. Serve that directory as a static site. Cloudflare Pages deploys this bundle from CI.

### Controls

- **WASD / arrows**: pan
- **Mouse wheel**: zoom
- **Left click**: select a unit or building
- **Drag**: box select
- **Shift + click**: add to the selection
- **Right click**: move, or gather when the cursor is on a resource
- **S**: stop
- **Esc**: pause

### Headless simulation

```bash
cargo run -p tools --bin headless_sim -- <ticks> <seed> [commands.ron]
```

The runner boots `SimRuntime`, spawns the skirmish, steps the requested ticks, and prints the snapshot hash.

### Replay check

```bash
cargo run -p tools --bin replay_runner -- assets/replays/move_villager.ron
```

Checkpoint mismatches exit non-zero. A replay with no checkpoints is rejected.

### Tests

```bash
cargo test --workspace
```

## Architecture

The sim advances only when something calls `SimRuntime::step`. Each step is one fixed tick. The client accumulates frame time and steps at the configured rate (default 20 Hz). Render FPS does not move units.

```
input → stamped command → SimRuntime::enqueue_commands
                              ↓
                         SimRuntime::step  (20 Hz)
                              ↓
                         WorldSnapshot
                              ↓
                    sim-id → sprite map + interpolation
```

Stamped commands keep their tick, player, sequence, and payload. `wasm_api` (feature `wasm_api`) exports `init`, `enqueue_commands`, `step`, and `get_snapshot` for a non-Bevy host. The Bevy client calls `SimRuntime` directly and does not run a second copy of the sim.

Grid coordinates stay in sim space (`x`, `z`). The client projects them to an isometric camera plane for drawing and unprojects pointer positions before it builds a command.

## Adding content

### Units

1. Add the variant to `shared/src/commands.rs` (`UnitType` and `UnitType::ALL`)
2. Add exactly one definition for it to `assets/data/units.roe` (the sim reads all unit stats from there)
3. Give it its marker components in `spawn_unit` in `sim/src/systems/production.rs`
4. Map the sprite in `client/src/presentation.rs`

### Buildings

1. Add the variant to `BuildingType`
2. Add the component and spawn path in `sim`
3. Map the sprite in the presentation module

### Technologies

Edit `assets/data/techs.roe`. Effects go through the modifier system.

## Limits

- Building construction and tech research commands are accepted and not yet applied
- Empire bonuses chosen in the menu are not yet applied to the sim skirmish
- Save writes a snapshot file. Loading that file does not restore `SimRuntime`
- Pathfinding is direct steering

## License

MIT
