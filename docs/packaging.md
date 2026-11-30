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

- Cloudflare Pages
- Netlify
- GitHub Pages
- An S3-compatible bucket

### Cloudflare Pages git builds

The connected project is `rise-of-empires`. `client/dist` is not committed, so the dashboard must run a build. In **Settings → Builds → Build configuration**:

| Field | Value |
| --- | --- |
| Build command | `bash scripts/cloudflare-pages-build.sh` |
| Build output directory | `client/dist` |
| Root directory | `/` |

Leave the output directory as `client/dist`. A blank build command skips Trunk and then fails with `Output directory "client/dist" not found`. `RUSTUP_TOOLCHAIN=stable` does not install Rust; the script does, then runs `trunk build --release`.

The git integration deploys every push to `main` to production, with automatic deployments enabled. Other branches get preview deployments. GitHub Actions only builds and checks the WASM bundle and uploads it as a `wasm-build` artifact. It does not deploy.

## Sim exports

A separate wasm-bindgen crate build exposes `init`, `enqueue_commands`, `step`, and `get_snapshot` without the renderer:

```bash
cargo rustc -p sim --target wasm32-unknown-unknown --release --features wasm_api --crate-type cdylib
```

The Bevy client does not call those exports. It links `sim` as a normal Rust library.
