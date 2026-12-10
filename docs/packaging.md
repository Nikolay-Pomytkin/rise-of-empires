# Packaging

The shippable client is the Bevy app in `client/`. Native binaries come from Cargo. The browser build comes from Trunk.

## Native

```bash
cargo build -p client --release
```

The binary is `target/release/client`. Do not enable the `dev` feature for this build. Linux packages need the usual Bevy runtime libraries (Wayland or X11, `libxkbcommon`).

Releases for players are built by `.github/workflows/release.yml`, with `--profile native-release` (see the README): a zip for Windows, a universal app for macOS (`scripts/package-macos.sh`) and a tarball for each of Linux x64 and ARM64 (`scripts/package-linux.sh`). The game finds its `assets` folder beside the executable, or in the macOS app's `Contents/Resources`.

The workflow asks for the newest Windows and macOS runners (`windows-latest`, `macos-latest`) rather than numbered ones. GitHub withdraws a numbered image after a couple of years, and a job that asks for one that is gone fails before it starts with "The configuration ... is not supported". The Linux jobs run inside an `ubuntu:22.04` container whatever the runner, which fixes the oldest C library the game needs.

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

### Cloudflare Pages

The site is the Cloudflare Pages project `rise-of-empires`. Production and previews reach it by different routes.

**Production** is deployed by GitHub Actions. On a push to `main`, once the tests and the site build pass, the `deploy-site` job in `.github/workflows/ci.yml` uploads `client/dist` with `wrangler pages deploy`. Cloudflare builds one site at a time, from nothing, so its own build of `main` could wait an hour behind previews; the Actions build has a cache and takes a few minutes. The job needs:

- Two repository secrets: `CLOUDFLARE_API_TOKEN` (a token with the permission Account → Cloudflare Pages → Edit) and `CLOUDFLARE_ACCOUNT_ID`.
- In the dashboard, **Settings → Build → Branch control**: automatic production branch deployments turned off. Left on, Cloudflare also builds every push to `main` itself, slowly, and deploys it a second time.

`site/_headers` is copied to the root of what is deployed, and Cloudflare Pages sends the headers in it: every page refuses to be shown in another site's frame, and the pages around the game (landing, sign-in, privacy, terms, wiki) run only the site's own script files and talk only to this site, GitHub and the game's server. A page there with a script written into it would silently not run, so `build-site.sh` fails on one. The game's own page (`/play/`) has no such policy yet. A site built for another server (`RISE_SERVER_URL`) needs that server's address in `site/_headers` and `site/signin/signin.js` too.

Only the newest commit on `main` is deployed. A run that finds `main` has moved on skips its deploy and leaves it to the newer commit's run.

**Previews** of other branches are built by Cloudflare's git integration (Branch control: preview branch set to all non-production branches). `client/dist` is not committed, so the dashboard must run a build. In **Settings → Builds → Build configuration**:

| Field | Value |
| --- | --- |
| Build command | `bash scripts/cloudflare-pages-build.sh` |
| Build output directory | `client/dist` |
| Root directory | `/` |

Leave the output directory as `client/dist`. A blank build command skips Trunk and then fails with `Output directory "client/dist" not found`. `RUSTUP_TOOLCHAIN=stable` does not install Rust; the script does, then runs `trunk build --release`.

On other branches and pull requests, GitHub Actions only builds and checks the site and uploads it as a `wasm-build` artifact. It does not deploy them.

## Sim exports

A separate wasm-bindgen crate build exposes `init`, `enqueue_commands`, `step`, and `get_snapshot` without the renderer:

```bash
cargo rustc -p sim --target wasm32-unknown-unknown --release --features wasm_api --crate-type cdylib
```

The Bevy client does not call those exports. It links `sim` as a normal Rust library.
