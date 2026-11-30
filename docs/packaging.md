# Packaging

The shippable client is the Bevy app in `client/`. Native binaries come from Cargo. The browser build comes from Trunk.

## Native

```bash
cargo build -p client --release
```

The binary is `target/release/client`. Do not enable the `dev` feature for this build. Linux packages need the usual Bevy runtime libraries (Wayland or X11, `libxkbcommon`).

Headless tools, which do not open a window:

```bash
cargo build -p tools --release
```

## Browser

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk
cd client
trunk build --release
```

Upload `client/dist/`. That directory contains `index.html`, the wasm module, the JS bindings, and `assets/` copied from `client/assets`.

Serve it as static files. Opening `index.html` from disk will not load wasm or assets. Any static host works:

- Cloudflare Pages (CI deploys `client/dist` on pushes to `main`)
- Netlify
- GitHub Pages
- An S3-compatible bucket

Required GitHub secrets for the Pages job:

- `CLOUDFLARE_API_TOKEN`
- `CLOUDFLARE_ACCOUNT_ID`

## Sim exports

A separate wasm-bindgen crate build exposes `init`, `enqueue_commands`, `step`, and `get_snapshot` without the renderer:

```bash
cargo rustc -p sim --target wasm32-unknown-unknown --release --features wasm_api --crate-type cdylib
```

The Bevy client does not call those exports. It links `sim` as a normal Rust library.
