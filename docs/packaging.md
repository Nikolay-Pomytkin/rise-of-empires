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

[Desktop releases](native-updates.md) build with `--profile native-release --features native-updater`. The workflow uses `scripts/pack-velopack.py` to produce a portable Windows ZIP, a universal macOS app ZIP and x64 and ARM64 Linux AppImages. The Linux tarballs retain manual updates. The game finds assets beside its executable or in the macOS app's `Contents/Resources`.

The packages don't hold `client/assets` as it is, but [packed for players](#packed-art). `scripts/stage-assets.sh` gathers what they ship. The workflow runs it once, in its `art` job, checks that no frame, team layer, building or portrait is missing, and every platform gets that same folder. The package scripts take the folder as their last argument. Without it they pack the art themselves, which needs Python 3 with Pillow and NumPy.

The workflow asks for the newest Windows and macOS runners (`windows-latest`, `macos-latest`) rather than numbered ones. GitHub withdraws a numbered image after a couple of years, and a job that asks for one that is gone fails before it starts with "The configuration ... is not supported". The Linux jobs run inside an `ubuntu:22.04` container whatever the runner, which fixes the oldest C library the game needs.

Headless tools, which do not open a window:

```bash
cargo build -p tools --release
```

## Packed art

`client/assets` holds the original art. A build in a checkout draws from it, so `cargo run` and `trunk serve` need no Python. Players get packed copies:

| | Originals | Website | Desktop packages |
|---|---|---|---|
| Unit sheets | 1,141 MB | 183 MB, a palette each | the same files |
| Terrain, resources, buildings | 176 MB | 59 MB, WebP at quality 94 | 110 MB, lossless WebP |

`scripts/pack-units.py` makes an 8-bit PNG of each animation, with a palette of its own. The sheets keep every frame, heading, anchor and source pixel dimension. A unit gets the 224 colours that stand best for its own, and its soft shadow 32 steps, so a fine gradient can band a little when magnified. Silhouettes have 16 shades and 16 levels of opacity. Every machine gives a sheet the same texels and colours. [Packed art beside the original](reviews/packed-art/README.md) shows what gets lost. See [unit review](miniatures.md) for checking packed sheets beside the originals.

`scripts/pack-world.py` makes full-resolution WebP copies of terrain, resources and buildings. The website's colours have quality 94, which can soften fine details. The desktop packages keep every texel (`--lossless`). Packing verifies exact alpha coverage on every image and exact RGBA on every lossless one. On the website those are the team masks, wave maps and winter ground data.

The game holds a packed sheet at 8 bits: a byte a texel in graphics memory, a quarter of full colour, and only its palette in main memory. The [sheet material](../client/src/render/sheets.rs) looks the colours up as it draws.

No build is told which art it has. A unit sheet says itself whether it has a palette, and [`world_image`](../client/src/shipped_assets.rs) takes the WebP copy of a building where there is one. So a package that was unpacked over an older one still draws every unit and building.

## Browser

Day-to-day development stays a plain Trunk dev server. It does not package the site for Cloudflare Pages:

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk
cd client
trunk serve
```

The release build is the whole website. It needs Node.js 20 or newer, Rust, Trunk and Python 3 with Pillow and NumPy (`python3 -m pip install Pillow numpy`). CI installs Trunk 0.22.3.

```bash
bash scripts/build-site.sh
```

The build writes the landing page at `/`, the game at `/play/`, and the wiki at `/wiki/` under `client/dist/`. Trunk uses Cargo's `release` profile (`opt-level = 3`, LTO, `strip`) and wasm-bindgen. The `data-wasm-opt="0"` setting disables Trunk's additional optimization pass.

The game draws its whole interface with egui, so Bevy's own interface, text and picking are left out of the features in `Cargo.toml` and `client/Cargo.toml`. They would add 7 MB to what a browser has to compile. After adding a feature or a plugin, `cargo tree -p client --target wasm32-unknown-unknown -i bevy_ui` should still find nothing.

Bevy can also read and write its types' fields by name. `bevy_reflect` lists the types it can do that with, over 500 of them, for apps that ask for all at once, and whatever is on the list stays in the program with all of its code. The game doesn't ask, and no feature leaves the list out. So `shared/inventory` stands in for the crate that keeps it, and keeps nothing (`[patch.crates-io]` in `Cargo.toml`). That is 7.6 MB less for a browser to compile and 0.7 MB less to download.

Serve the directory over HTTPS or on localhost so the browser can verify the parts with Web Crypto. Opening `index.html` directly from disk will fail. Supported static hosts include the following.

- Cloudflare Pages
- Netlify
- GitHub Pages
- An S3-compatible bucket

### Cloudflare Pages

GitHub Actions builds the site with `bash scripts/build-site.sh` and publishes production to the Cloudflare Pages project `rise-of-empires`.

`scripts/package-wasm.mjs` checks every site file against the [25 MiB per-file limit](https://developers.cloudflare.com/pages/platform/limits/). The game stays one linked Rust program:

- The entry script and its `snippets/` directory ship together under `/play/client-<hash>/`. The hash covers their paths and contents. Changing a helper gives both the import and preload fresh URLs, even if wasm-bindgen reused its name. The script bytes and Trunk's integrity checks stay intact.
- At 25 MiB or under, Trunk's wasm file and its preload and initializer URLs stay as Trunk wrote them.
- Above 25 MiB, the build writes 12 MiB parts with a shorter final part as needed. Each filename includes a hash of its contents and the `.wasm` extension. The build verifies each part, replaces Trunk's wasm preload and initializer URL, then removes the original file. Unexpected Trunk output fails the build.
- A small script in the page's head asks for all parts at once (`downloadGame`). It verifies each part's SHA-256 digest and decoded length before streaming the bytes in order into one `application/wasm` response for wasm-bindgen. All parts are required to start the game.
- Beside each part the build puts the same packed as small as brotli can make it, which takes half a minute, and [a Pages Function](#the-packed-program) sends that one to browsers that take it: 7.5 MB in all instead of 11.2.
- The loading screen shows how much has arrived and stays for as long as something still comes, since a slow connection needs minutes. A part whose connection drops or goes silent is asked for again, six times in all, and time spent offline doesn't count. If a part can't be had, the loading screen names it and offers a reload.
- The bar reaches 100% once all parts pass verification. The page tracks script loading, game startup and graphics initialization separately. After 15 seconds in one of these stages, the player can reload or keep waiting. A failed module import offers an immediate reload.
- On a phone or a tablet without a mouse or trackpad, the page says the game needs one and downloads nothing until the visitor asks for it anyway.

#### The packed program

Cloudflare packs text and Wasm on the way out, but quickly rather than well: the program was sent as 11.2 MB. Pages has no way to say that a file is packed already (its own code would pack it a second time), so [`functions/play/[file].js`](../functions/play/[file].js) does. It answers a browser that takes brotli with the part's `.br` copy, and passes everybody else on to the plain part of the same name. `site/_routes.json` lets nothing but `/play/*.wasm` through it: every other file stays a static one, which costs nothing and isn't counted.

A download is one call per part, so four. The free plan has 100,000 calls a day for the whole account. Once they are used up Pages goes on with the plain parts as if there were no function (the project is set to "fail open"), so they have to stay on the site.

`wrangler pages deploy` finds the `functions` folder by itself when it runs in the repository's root, as `ci.yml` does. To try it: `npx wrangler pages dev client/dist`. After a deploy, this should say the size of the part's `.br` file:

```bash
curl -s -H 'Accept-Encoding: gzip, deflate, br, zstd' https://rise-of-empires.com/play/<part>.wasm | wc -c
```

**Player download size.** Budget up to **400 MB** (400,000,000 bytes) for the compressed web bundle and all game assets a player downloads over a match. Include the page, JavaScript, every Wasm part, fonts, shaders and art. Count actual transfers with the browser cache enabled.

Start with a fresh browser profile and open the Network panel before loading `/play/`. Record transferred bytes when the Quick Battle clock starts, then keep recording through later ages and encounters with other cultures. The first number measures startup only. Compare the cumulative transfer at the end of the match with the budget. Repeat with different empires.

The website build [packs the art](#packed-art) before Trunk, and the production client hashes the packed files for cache invalidation. The browser chooses the shipped extension from the asset version table. Only content-versioned game files should use the long-lived cache rules in `site/_headers`.

Unit sheets are [fetched and decoded in the order the player would miss them](../client/src/render/sheets/arrivals.rs), a few rows at a time within what each frame can spare. Units in view come first, then units elsewhere that the player can see, then the other animations of those in view. Until an animation arrives its unit plays another that has, and a promoted unit keeps its old look. Every other picture is [unpacked by up to three workers](../client/src/render/pictures.rs) beside the page, and each frame takes in as many as it has time for. The workers run the game's own module, so a picture looks the same in every browser. Each worker leaves after five seconds without a job, including in the menus. The next picture can start another. Where they can't run, the game unpacks the pictures itself, one after another across frames. `node --test scripts/test-web-pictures.mjs` checks how the work is handed out.

The main menu keeps its wordmark and six paintings in `client/assets/menu/`. Pause and Settings share `pause.png` in the same folder. Settings loads its icons and fog previews from `settings.webp` when first opened. To rebuild that sheet, decode `docs/fog/{clouds,atlas,shroud}.webp` to same-named PNGs beside a copy of `tools/art/settings.svg`, render the SVG at 1344 × 256 with resvg and encode with `cwebp -lossless -exact -m 6`. Transparent pixels must keep their original RGB for egui. Render `tools/art/pause.svg` at its intrinsic size (884 × 1024) after the wordmark, since it uses the crest from `wordmark.png`. Desktop packages include 1080p, 1440p and 2160p copies of each painting. The client chooses the smallest that covers the physical viewport, up to 4K. The browser always requests 1080p. `client/build.rs` skips both larger sizes when hashing browser assets, and `scripts/build-site.sh` removes them after Trunk copies the asset tree. The site test checks the published files and Wasm asset paths together.

On web, the shared temperate terrain starts loading in the menu. In a new skirmish the game waits for the map's climates, the starting city, citizens standing, walking, sawing and hammering, and the sheets of units in view. Foundations and frames for two- and three-tile sites load alongside them. Once the town is ready, the game waits at most another half second for those pictures. Late pictures keep loading during play. The tilled field and the sowing pose start downloading early without holding the clock. So do the farm, lumber camp and mine buttons unless the browser asks to save data. Picking a farm requests the pig pen too. Other citizen poses follow two files at a time, with the work or rowing animation of the chosen workplace taking priority. A pose needed on screen goes to the front. Once the last jobs are on their way, the game prefetches other buildings three at a time. Choosing a building or seeing one on the map can still request its art immediately.

Tutorials, replays and saves still wait for every local citizen pose. A restored city with other buildings waits for all its buildings. A server match never stops for the client's artwork. After five seconds back in the menus the browser lets go of the last match's cultures and climates, keeping the shared temperate terrain. Pausing a match keeps its art.

The menu can fetch the expected opening files ahead of time, including the first icons and sounds. A browser asking to save data skips this step. For startup comparisons, use the same Quick Battle seed and network speed in fresh profiles. Time from the click until the loading note disappears and the game accepts orders. Measure the initial engine download separately.

To force parts on a smaller build, run `WASM_PART_MIB=12 bash scripts/build-site.sh` (an integer from 1 to 25). `node --test scripts/test-package-wasm.mjs` runs the fixture checks, including a single file, an oversized module, a file over 25 MiB, dropped and silent connections, and a missing, short, or corrupt part. `TEST_SITE=client/dist node --test scripts/test-package-wasm.mjs` also checks the built site: every file's size, and the wasm module's digests, reassembly, and validation. CI runs that before upload.

A plain `trunk build --release` in `client/` still builds only the game, into `client/dist/`, without the landing page, the wiki, or the part split.

**Production** deploys from `main` after tests and the site build pass. The `deploy-site` job in `.github/workflows/ci.yml` uploads `client/dist` with `wrangler pages deploy`. It uses the repository secrets `CLOUDFLARE_API_TOKEN` (Account → Cloudflare Pages → Edit) and `CLOUDFLARE_ACCOUNT_ID`.

In Cloudflare Pages branch controls, keep `main` as the production branch, automatic production deployments off and preview deployments set to **None**. Keep PR comments disabled. This leaves GitHub Actions as the sole publisher.

`site/_headers` is copied to the root of what is deployed, and Cloudflare Pages sends the headers in it: every page refuses to be shown in another site's frame, and the pages around the game (landing, sign-in, privacy, terms, wiki) run only the site's own script files and talk only to this site, GitHub and the game's server. A page there with a script written into it would silently not run, so `build-site.sh` fails on one. The game's own page (`/play/`) has no such policy yet. A site built for another server (`RISE_SERVER_URL`) needs that server's address in `site/_headers` and `site/signin/signin.js` too.

Only the newest commit on `main` is deployed. A run that finds `main` has moved on skips its deploy and leaves it to the newer commit's run.

**Pull requests** still run the site build and checks. Download the `wasm-build` artifact from the GitHub Actions run and serve it locally to review the site. PRs do not publish a Pages deployment.

## Sim exports

A separate wasm-bindgen crate build exposes `init`, `enqueue_commands`, `step`, and `get_snapshot` without the renderer:

```bash
cargo rustc -p sim --target wasm32-unknown-unknown --release --features wasm_api --crate-type cdylib
```

The Bevy client does not call those exports. It links `sim` as a normal Rust library.
