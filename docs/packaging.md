# Packaging

The shippable client is the Bevy app in `client/`. Native binaries come from Cargo. The browser build comes from Trunk.

## License notices

`scripts/stage-licenses.sh` copies the software license, art license, licensing
guide and Cinzel notice into `licenses/` beside the desktop assets, inside
`Contents/Resources/` on macOS and at `/licenses/` on the website. Run
`bash scripts/test-package-licenses.sh` to exercise packaging with a tiny asset
tree. The [server image](../server/README.md) carries its own software notices.

## Native

Budget up to **10 GB** (10,000,000,000 bytes) per installed application. Measure the unpacked app for each platform, including its executable, bundled libraries and assets. Exclude the download archive, build cache and player saves.

```bash
cargo build -p client --release
```

The binary is `target/release/client`. This uses the `release` profile (`opt-level = 3`, fat LTO). Do not enable the `dev` feature for this build. Linux packages need the usual Bevy runtime libraries (Wayland or X11, `libxkbcommon`) and `libasound` for audio.

Releases for players are built by `.github/workflows/release.yml`, with `--profile native-release` (see the README): a zip for Windows, a universal app for macOS (`scripts/package-macos.sh`) and a tarball for each of Linux x64 and ARM64 (`scripts/package-linux.sh`). The game finds its `assets` folder beside the executable, or in the macOS app's `Contents/Resources`.

The workflow asks for the newest Windows and macOS runners (`windows-latest`, `macos-latest`) rather than numbered ones. GitHub withdraws a numbered image after a couple of years, and a job that asks for one that is gone fails before it starts with "The configuration ... is not supported". The Linux jobs run inside an `ubuntu:22.04` container whatever the runner, which fixes the oldest C library the game needs.

Headless tools, which do not open a window:

```bash
cargo build -p tools --release
```

## Browser

Day-to-day development stays a plain Trunk dev server. It does not package the site for Cloudflare Pages:

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk
cd client
trunk serve
```

The release build is the whole website. It needs Node.js 20 or newer, Rust, Trunk and Python 3 with Pillow (`python3 -m pip install Pillow`). CI installs Trunk 0.22.2.

```bash
bash scripts/build-site.sh
```

The build writes the landing page at `/`, the game at `/play/`, and the wiki at `/wiki/` under `client/dist/`. Trunk uses Cargo's `release` profile (`opt-level = 3`, LTO, `strip`) and wasm-bindgen. The `data-wasm-opt="0"` setting disables Trunk's additional optimization pass.

Serve the directory over HTTPS or on localhost so the browser can verify the parts with Web Crypto. Opening `index.html` directly from disk will fail. Supported static hosts include the following.

- Cloudflare Pages
- Netlify
- GitHub Pages
- An S3-compatible bucket

### Cloudflare Pages

The site is the Cloudflare Pages project `rise-of-empires`. Production and previews reach it by different routes. Both run `bash scripts/build-site.sh` from the repository root.

`scripts/package-wasm.mjs` checks every site file against the [25 MiB per-file limit](https://developers.cloudflare.com/pages/platform/limits/). The game stays one linked Rust program:

- At 25 MiB or under, Trunk's wasm file and the page that loads it stay as Trunk wrote them.
- Above 25 MiB, the build writes 12 MiB parts with a shorter final part as needed. Each filename includes a hash of its contents and the `.wasm` extension. The build verifies each part, replaces Trunk's wasm preload and initializer URL, then removes the original file. Unexpected Trunk output fails the build.
- The browser preloads the parts in parallel. The loader verifies each part's SHA-256 digest and decoded length before streaming the bytes in order into one `application/wasm` response for wasm-bindgen. All parts are required to start the game. If any part fails, the loading screen names it and offers a reload.

**Player download size.** Budget up to **400 MB** (400,000,000 bytes) for the compressed web bundle and all game assets a player downloads over a match. Include the page, JavaScript, every Wasm part, fonts, shaders and art. Count actual transfers with the browser cache enabled.

Start with a fresh browser profile and open the Network panel before loading `/play/`. Record transferred bytes when the Quick Battle clock starts, then keep recording through later ages and encounters with other cultures. The first number measures startup only. Compare the cumulative transfer at the end of the match with the budget. Repeat with different empires.

The website build runs `scripts/pack-web-units.py` before Trunk. Each animation gets an indexed PNG palette. The unit sheets keep every frame, heading, anchor and source pixel dimension. Fewer colours and opacity levels can produce some banding. Native builds and plain Trunk builds use the original RGBA sheets. The production client hashes the staged files for cache invalidation. Decoded GPU memory is unchanged. See [unit review](miniatures.md) for checking the two sets side by side.

`scripts/pack-web-world.py` stages full-resolution WebP copies of terrain, resources and buildings for production web builds. Colour uses quality 94, which can soften fine details. Packing verifies exact alpha coverage on every image and exact RGBA on lossless team masks, wave maps and winter ground data. The source PNGs stay in place for native and plain Trunk builds. The browser chooses the shipped extension from the asset version table. Only content-versioned game files should use the long-lived cache rules in `site/_headers`.

The main menu keeps its wordmark and six paintings in `client/assets/menu/`. Desktop packages include 1080p, 1440p and 2160p copies of each painting. The client chooses the smallest that covers the physical viewport, up to 4K. The browser always requests 1080p. `client/build.rs` skips both larger sizes when hashing browser assets, and `scripts/build-site.sh` removes them after Trunk copies the asset tree. The site test checks the published files and Wasm asset paths together.

On web, the shared temperate terrain starts loading in the menu. A fresh solo match waits for the map's climates, the starting city and the player's citizen sheets. Other buildings prefetch three at a time after that, and placement can request a building early. Restored cities with existing buildings wait for the full set. Portraits and command icons load on demand. For startup comparisons, use the same Quick Battle seed and network speed in fresh profiles. Time from the click until the loading note disappears and the game accepts orders. Measure the initial engine download separately.

To force parts on a smaller build, run `WASM_PART_MIB=12 bash scripts/build-site.sh` (an integer from 1 to 25). `node --test scripts/test-package-wasm.mjs` runs the fixture checks, including a single file, an oversized module, a file over 25 MiB, and a missing, short, or corrupt part. `TEST_SITE=client/dist node --test scripts/test-package-wasm.mjs` also checks the built site: every file's size, and the wasm module's digests, reassembly, and validation. CI runs that before upload.

A plain `trunk build --release` in `client/` still builds only the game, into `client/dist/`, without the landing page, the wiki, or the part split.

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

Leave the output directory as `client/dist`. A blank build command skips Trunk and then fails with `Output directory "client/dist" not found`. `RUSTUP_TOOLCHAIN=stable` does not install Rust; the script does, then runs `scripts/build-site.sh`. The Pages build image supplies Node.js.

GitHub Actions also checks the site and saves the `wasm-build` artifact on pull requests. If the Pages git build keeps timing out, the repository owner can prefix the subject of a commit on an open, same-repository PR with `[CF-Pages-Skip] [preview] ` followed by the description. The [first tag skips the Pages git build](https://developers.cloudflare.com/pages/configuration/git-integration/github-integration/#skipping-a-build-via-a-commit-message). With both tags, the `preview-site` job uploads the checked artifact to `https://pr-<number>.rise-of-empires.pages.dev/` after both CI jobs pass, provided that commit is still the open PR's head. The next ordinary push resumes the usual branch preview. Production still deploys only from `main`.

## Sim exports

A separate wasm-bindgen crate build exposes `init`, `enqueue_commands`, `step`, and `get_snapshot` without the renderer:

```bash
cargo rustc -p sim --target wasm32-unknown-unknown --release --features wasm_api --crate-type cdylib
```

The Bevy client does not call those exports. It links `sim` as a normal Rust library.
