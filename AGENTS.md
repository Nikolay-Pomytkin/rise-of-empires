# AGENTS

## Project overview

Rise RTS is a real-time strategy game. Gameplay lives in a deterministic Rust simulation. The client is Bevy 0.17 and ships natively and as WebAssembly. There is no second renderer.

## Repository layout

- `shared/`: IDs, commands, resources, snapshots. No Bevy.
- `sim/`: Fixed-tick simulation, `SimRuntime`, optional `wasm_api`.
- `client/`: Bevy client. Reads snapshots, sends stamped commands.
- `tools/`: `headless_sim` and `replay_runner`.
- `assets/`: empire data (`assets/data/empires/*.roe`) and replay fixtures. Unit, tech, and animation data live in `client/assets/data/`.

`docs/web-client-migration.md` records the retired TypeScript/Pixi direction. Do not add a Pixi or TypeScript gameplay path.

## Dependency direction

`shared ← sim ← client`. The sim crate must not depend on the client. Render entities are not authoritative. Do not advance the sim from the render frame rate. Do not replace `SimRuntime::{init, enqueue_commands, step, get_snapshot}`.

## Build and run

- Native: `cargo run -p client`
- Faster native iteration: `cargo run -p client --features dev` (never for release or WASM)
- Browser: `cd client && trunk serve`
- Production WASM: `cd client && trunk build --release` → `client/dist/`
- Headless: `cargo run -p tools --bin headless_sim -- <ticks> <seed> [commands.ron]`
- Replay: `cargo run -p tools --bin replay_runner -- <replay.ron>`

## Testing

- `cargo test --workspace`
- CI also runs `cargo fmt --all -- --check`, `cargo build -p client`, `trunk build --release`, and checks that `client/dist` contains the Bevy wasm artifact.

## Best practices

- **Determinism first.** No wall-clock time, unseeded RNG, or unordered iteration in the sim. Movement uses the tick duration from `TickScheduler`.
- **Snapshots are the render API.** Keep a stable sim-id → visual-entity map. Interpolate. Do not copy sim components onto render entities.
- **Commands stay stamped** (tick, player, sequence, payload).
- **Data-driven content.** Prefer `.roe` files. Keep `shared` enums in sync.
- **Browser assets** load through Bevy's asset server (HTTP). Do not read the filesystem from WASM code.
- **One fixed-tick driver.** The client calls `SimRuntime::step`. Do not also run `SimPlugin` inside the Bevy app.

## Common updates

- **New units**: `shared/src/commands.rs` (`UnitType`), `client/assets/data/units.roe`, `sim/src/systems/production.rs`, `client/src/presentation.rs`.
- **New buildings**: `BuildingType`, sim spawn, presentation sprite map.
- **New techs**: `client/assets/data/techs.roe`.
