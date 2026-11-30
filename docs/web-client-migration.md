# Web client history

An earlier pass moved rendering toward a TypeScript + Pixi app in `web-client/`, with the Rust sim behind a small WASM bridge and a mock bridge in the browser.

That direction is retired. The active client is Bevy 0.17 in `client/`, built for the desktop with Cargo and for the browser with Trunk. The Pixi mock, the Vite app, and the second source of truth have been removed.

What stayed:

- `SimRuntime` (`init`, `enqueue_commands`, `step`, `get_snapshot`)
- Optional `sim` feature `wasm_api` for a non-Bevy host
- Stamped commands and `WorldSnapshot`
- Fixed 20 Hz ticks

What the Bevy client does instead of the Pixi loop:

- Steps `SimRuntime` from accumulated frame time
- Spawns and despawns sprites from snapshots
- Keeps sim grid coordinates separate from the isometric camera plane
- Loads sprites over HTTP in the browser

See the README for run commands.
