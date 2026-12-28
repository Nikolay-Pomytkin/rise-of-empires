# Development

[Play Rise of Empires](../README.md) · [Quick start](#quick-start) · [Tests](#tests) · [Architecture](#architecture) · [Adding content](#adding-content)

The game runs the same Rust simulation on desktop, in the browser and on the multiplayer server. The Bevy client draws the world from snapshots of that simulation. Run the commands below from the repository root unless a step changes directories.

## Project structure

```
rise-of-empires/
├── shared/     # IDs, commands, resources, snapshots
├── sim/        # Deterministic simulation and SimRuntime
├── protocol/   # Multiplayer wire protocol
├── server/     # Multiplayer server, accounts, match history and test bot
├── client/     # Bevy 0.20 client (native and WASM)
├── tools/      # headless_sim, replay_runner, random_orders and the website's wiki
├── assets/     # Game data (.roe) and replay fixtures
└── docs/       # Gameplay guides, design notes and packaging instructions
```

Dependency direction is `shared ← sim ← client`, and `shared ← protocol`. The sim crate does not depend on the client.

## Quick start

### Prerequisites

- Rust 1.97.1+ via [rustup](https://rustup.rs/) (CI uses 1.101.0), with the `wasm32-unknown-unknown` target for browser builds
- [Trunk](https://trunkrs.dev/) for the browser client (CI installs 0.22.3)
- Node.js 20+ and Python 3 with Pillow and NumPy for the production website build (`bash scripts/build-site.sh`). `trunk serve` can run without them. Packaging the desktop game needs the same Python
- Linux desktop builds need X11/Wayland development packages (`libxkbcommon`, `libwayland`) and ALSA headers (`libasound2-dev` on Debian and Ubuntu)

### Native client

```bash
cargo run -p client
```

`cargo run -p client --features dev` enables Bevy dynamic linking for faster rebuilds. Do not use that feature for release or WASM builds.

The [main menu](menu/harbor.webp) opens on a random painting and cycles through the ages. Use **← / →** to change paintings, **H** to hold a scene while its animation continues, or **Space** to pause and resume motion. Navigate the menu with **↑ / ↓** and **Enter**, or click an option.

Adjust music, effects and ambience under **Settings → Audio** from the main menu or during a match. [Listen to a one-minute preview and read how the score works](audio.md).

### Multiplayer

Single-player needs no server. For multiplayer, the client connects to the [match server](../server/README.md), which runs the match. Choose **Multiplayer** on the main menu, then host a lobby and share its code, or join one.

Release builds use `wss://server.rise-of-empires.com/ws`. Development builds
connect to `ws://127.0.0.1:8080/ws`. Start the server in a second terminal
with `BIND=127.0.0.1 cargo run --locked -p rise-server`.

**Play on another server** saves a custom address for next time. The client
always reads its built-in default from the current build. Set `RISE_SERVER_URL`
at build time to override it. A page served over HTTPS requires a `wss://` server.

### Browser client

```bash
rustup target add wasm32-unknown-unknown
cd client
trunk serve
```

### Website

```bash
bash scripts/build-site.sh
```

This builds the whole site into `client/dist/`: the landing page from `site/` at `/`, the web game at `/play/`, and the wiki at `/wiki/`. The game is compiled for speed. When the wasm module is over Cloudflare Pages' 25 MiB per-file limit, the build publishes it as ordered 12 MiB parts of that same module. Serve that directory as a static site. CI runs this script and, on `main`, deploys the result to Cloudflare Pages. Pull requests keep the checked site as the `wasm-build` artifact in GitHub Actions without publishing a Pages preview. The landing page reads the latest GitHub Release to fill in its download buttons. The web budget is 400 MB for the compressed game and all assets downloaded during a match. The installed native app can use up to 10 GB including assets, and takes 500 to 600 MB. See [packaging](packaging.md) for measurement instructions.

The wiki is generated from the game's data files and constants (`tools/src/wiki/`), so its numbers can't drift from the game. Its sentences are written by hand: a changed rule needs its sentence changed there too. To write it on its own: `cargo run -p tools --bin wiki -- <dir>`. Its pages borrow portraits from the game build (`../play/assets/`) and styles from `site/style.css` and `site/wiki.css`.

### Desktop releases (Windows, macOS, Linux)

The version lives in `Cargo.toml` (`[workspace.package] version`) and follows semver. To ship a release, run `scripts/release.sh bump 0.2.0`, commit `Cargo.toml` and `Cargo.lock`, and merge as usual. When the higher version reaches `main`, `.github/workflows/release.yml` does the rest: it runs the tests, builds `RiseOfEmpires-windows-x64.zip`, `RiseOfEmpires-macos-universal.zip` (Apple silicon and Intel) and `RiseOfEmpires-linux-x64.tar.gz` and `-linux-arm64.tar.gz`, tags that commit `v0.2.0`, and publishes them as a GitHub Release, which the website links to. If the tests or a build fail, nothing is tagged or published.

Other ways to run it:

- **By hand** (Actions → Release → Run workflow): builds the packages and attaches them to the run, without publishing. A run from a branch tries that branch's workflow.
- **By hand, with "publish" ticked**, on `main`: releases the version `main` has, if it has no tag yet. This is for the first version, which no bump brought to `main`, and for trying again after a release that failed.
- **By pushing a tag** (`scripts/release.sh tag`, then `git push origin v0.2.0`): builds and publishes that commit. The workflow refuses a tag that doesn't match `Cargo.toml`.
- **From GitHub's Releases page** ("Draft a new release"): GitHub attaches only a copy of the source there. Tag the release `v0.2.0`, the version in `Cargo.toml` with a `v` in front, and the workflow builds the packages and attaches them to it, some twenty-five minutes later. Under any other tag the release would stay without the game, so the workflow fails and says how to mend it.

`scripts/release.sh plan` decides which of these a run is, and `scripts/release.sh publish` makes the release or adds to one that is there. `scripts/test-release.sh` (run by CI) tests both.

The Linux builds are made inside Ubuntu 22.04, so they run wherever the C library is at least that new (glibc 2.35: Ubuntu 22.04, Debian 12, Fedora 36 and later), and they need a graphics driver with Vulkan. `scripts/package-linux.sh` and `scripts/package-macos.sh` make the same packages from a local build, with the art packed as it is for the website and its scenery lossless.

A downloaded game doesn't update itself. Once at startup it asks GitHub which release is the latest, and if that is newer the main menu offers it (a button that opens the release's page); the settings can switch the check off. The browser game is always the newest.

The apps aren't code-signed by a paid certificate yet: Windows SmartScreen and macOS Gatekeeper ask players to allow them on first launch, as the download page explains.

## Testing and simulation

### Headless simulation

```bash
cargo run -p tools --bin headless_sim -- <ticks> <seed> [commands.ron] [--ai <0-7>] [--difficulty <easy|medium|hard>] [--victory <capital|conquest|territory|wonders|classic>] [--start-age <1-8>] [--final-age <1-8>] [--stock <standard|stocked|rich>] [--peace <0|5|10>] [--fast-economy] [--no-requirements] [--no-goals]
```

The runner boots `SimRuntime`, spawns the skirmish, steps the requested ticks, and prints each player's totals and the snapshot hash. `--ai` adds computer opponents, which play as the run goes.

### Replay check

```bash
cargo run -p tools --bin replay_runner -- assets/replays/move_citizen.ron
```

Checkpoint mismatches exit non-zero. A replay with no checkpoints is rejected.

### Random orders

```bash
cargo run --release -p tools --bin random_orders -- <first seed> <matches> <ticks> [threads]
```

Gives every player of each match random orders, many of them senseless, and checks after each tick that a saved match runs on as the one it was saved from, that a client sent only the changes holds the same world, and that nothing is where it can't be. It names the match, the tick and the last order of whatever goes wrong, and exits non-zero.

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

### Computer opponents

A computer player lives in the sim (`sim/src/systems/ai.rs`). On its turn it looks at what it knows of the world and queues ordinary stamped commands for the next tick, so it follows the same rules as a human and a match replays from its seed, its `SkirmishSetup`, and the human's commands. Its only source of chance is a generator of its own, seeded from the match seed and its player id.

Every opponent starts with the same base as you. It staffs farms, lumber camps and mines, trains a mixed army and sends local troops to meet intruders. On Medium and Hard they turn back when a chase leads them past the border, and wait there for a while in case the raiders return. Its first offensive waits at least 15 minutes on Easy, 10 on Medium or 6 on Hard, give or take a few for its style (below). Easy sends its soldiers straight at the nearest reachable city.

The fog of war hides you from them, as it hides them from you. An opponent sees whoever is near its own people and buildings, your borders where it has been, and what everyone is told. Its scouts ride out as soon as its barracks stands (two on Hard and Medium, one on Easy), find the others, and come by their cities every few minutes. It remembers the soldiers it saw for five minutes. So it attacks only a city it has found, it judges the defenders by its last look, and an army you keep out of sight comes as a surprise. Its scouts turn back when they see soldiers coming, Hard ones soonest. Kill them and it stays in the dark for a while: it trains the next one after two minutes.

On Medium and Hard, an opponent plays in the style that suits its empire and its leader:

- A **Warmonger** goes to war first. It opens with half as many soldiers again, sets out three minutes sooner and waits least for a better chance. It favors early barracks and cavalry, and has fewer citizens than the others to pay for it all.
- An **Expansionist** wants land. It claims its next city as soon as half its army is up, and on Medium founds one more than the others do. Its army is smaller than usual and sets out five minutes later.
- An **Isolationist** stays at home for six minutes more. It improves its city before its army and puts more citizens to work in it, builds a temple early, and leaves a quarter of its soldiers at home when it attacks.
- A **Merchant** grows rich first. It keeps a small guard and the most citizens, trades even when fishing is possible, and starts no war of its own for ten minutes more.

Each pays for what it has more of with less of something else, so none is far stronger than the others. Hover over an opponent in the empire standings to see its style.

What an empire and its leader give says which style suits them, by points (`sim/src/systems/ai/styles.rs`). Better soldiers and siege engines and quicker training speak for the Warmonger; trade, tribute, taxation, gold and storage for the Merchant; more cities, wider borders and better ships for the Expansionist; stronger cities, attrition, healing, and quicker building and research for the Isolationist. So Napoleon attacks, Qin Shi Huang digs in, Victoria trades and Isabella I spreads. Several opponents share the styles out: the first four have four different ones, and any after them share them out again. Of all ways to do that they get the one that suits them best together, and the seed decides between ways that are as good.

Medium and Hard opponents train the soldiers that beat the ones they have seen: field nothing but archers and you will meet cavalry. Knowing nobody they train some of each kind, and more of those their ruler makes stronger, so Alexander rides and Napoleon brings an extra gun. They also keep pace with the largest army they have seen: Medium with four soldiers for every five of theirs, Hard with nearly as many. Those come before more citizens and whatever else they save up for. Easy ones train the same mix against everyone, however many they are.

Medium and Hard opponents guard gates and narrow approaches. With enough in store to replace an army, they put up a castle in their capital's city. When three soldiers or more come near one of theirs, the archers at hand go in and shoot from its walls until they have gone. They go for a city they outnumber, a rival's capital first where losing it puts that rival out, and for one held as well as their own only after waiting for a better chance, or once they have enough in store to replace an army. Everyone fit to fight goes, so while an army stands at your gates few guard its own cities, unless an Isolationist sent it. But up to the Medieval Age they stay at home while an army about as large as theirs is out, or has left the place they last saw it at, and a wave that learns of one early on its way turns back. A wave runs after nobody on its way: it fights the soldiers who bar it and passes scouts and citizens by. A larger one gathers out of sight of the city, so that its horsemen don't arrive alone. Then the foot soldiers make for the town center, past your farms, and siege engines behind them strike it from as far off as they reach. The horsemen ride round the side once the others are at grips, and can raid staffed workplaces they find undefended. Archers and horsemen fight your soldiers there, and of the infantry as many as it takes, while the rest hack at the town center. A large wave sends its badly wounded home to heal, and everyone turns back if the capital is threatened. Walls hold it up only until it has broken through: everybody near goes for the same piece. If your beach is walled up it lands beside your land and comes from there. A city they take they hold until it has settled, and a capital they lose they try to take back at once. Replacements stay home until the next expedition. When every rival is overseas, opponents seek a dockyard. Medium and Hard gather their soldiers on the far shore before they move inland.

Across water Medium and Hard also keep warships, more of them the larger their army, and more again under Elizabeth I, Yi Sun-sin or Peter I. They sink fishing boats, shoot at soldiers near the shore, and shell dockyards and cities there. When you build a fleet, they build one to beat it, as far as their army allows. They meet your ships when they have enough of their own near. If not, they make for their port, and with your ships off it no fishing boat goes out. Soldiers rowing across can't strike back, but they are as fast as warships, so a few ships sink only a few of them. Easy builds no warships. Once it has seen yours, its soldiers row over together instead of one by one.

From the Industrial Age on, once they pump oil, Medium and Hard opponents fly. They lay an airfield as soon as something worth a raid is in its reach, as often as not siege engines on their way to them, and once most of their army is up they buy the rest: two squadrons for Medium and three for Hard besides their army, the Fighter-Bomber, and for Hard, with its whole army in its last age, a second airfield. They bomb what costs you most for what your guns, Destroyers and fighters are likely to cost them: siege engines and warships in their sight more often than not, then oil wells, universities and refineries. They send enough squadrons to bring it down, or none. Like you, they bomb only what they have seen. Your own airfield they answer once they have seen it, or after your first raid, with anti-air guns, three together at the four places where bombs would hurt them most. An Easy opponent never reaches the age that has aircraft.

Difficulty sets how often it decides and how large an economy and army it aims for. The army grows with the ages and the population cap: from the Industrial Age on, a Hard opponent aims for about two fifths of its cap in soldiers and siege engines and a Medium one for about a quarter, more or less of it as its style asks, and an Easy one never for more than a tenth. The workforce grows with them. Citizens move from what it has plenty of to what it is short of, counting what it is saving up for. Whoever a raid leaves it with grows food first, until it can train others. While raiders outnumber the soldiers at home, Medium and Hard opponents train more of those before anything else. An opponent that saves up for something sets that aside and spends what is left over, so nothing it can't have yet (or can't have at all) keeps the rest waiting. If it finds no room for a building, it goes on with the rest and looks again later. Once the enemy has gone, it mends its damaged buildings.

Every opponent goes up the ages, Easy as far as the Medieval Age and Medium and Hard to the last. It builds a library, completes three of the age's four Library tracks (Scribes first, which unlocks a university), keeps scholars for knowledge and saves up for the advance once its price is one it can gather, while half its army is up. For gold it sends out fishing boats where its borders reach fish, raises a market to sell what it has plenty of, or founds a city far enough away to trade with and aims to keep up to four caravans trading, one per settled city. With plenty of gold it buys what it has run out of, unless that is dear.

Medium and Hard opponents give each city a granary, a lumber mill and a smelter, starting with the one for the resource they are short of, and research the upgrades there. They build a stable for cavalry and mounted archers, a siege factory for catapults and trebuchets, a temple, a second barracks (Hard a third) and a castle in their capital, upgrade the soldiers they field as each era allows, and pump oil once oil wells are allowed. A Hard opponent goes up to three cities, its first one included, first researching what raises its city limit at a library (Civic), and builds more universities in the later ages. With their realm seen to, they raise wonders: one for Medium and up to two for Hard, the cheapest nobody has finished whose price they can store and come by, and one they have everything for before one they must work for. They work toward the rest: farms, a library, a temple or a university in more cities, castles, the soldiers or scholars asked for, trade roads, oil wells, or a wall along their capital's border. In a match won by wonders they build one in every city that has room, each as soon as they can pay for it (saving up only for the first), and a Hard one goes up to six cities to hold them.

In a match won by land, Medium and Hard opponents settle. They found each city as soon as half their army is up and their city limit allows, until Medium has four and Hard six, where it brings the most land and with several citizens to build it. They keep a few more citizens for every city, research Civic ahead of Commerce, and with most of their army up push their borders with a temple in every city and religion. A rival's countdown is an emergency. They found another city or push their borders, with every hand they can spare, and unless a city of their own stops it in time, everyone who can get there marches on the rival's nearest or weakest city. A Hard opponent turns on a rival who is close to a countdown before it starts. While a countdown of their own runs, they keep their army at home and put soldiers first. An Easy opponent plays such a match like any other, so it won't stop you.

No level gets free resources.

Opponents at one level do not play alike. Each has a temperament, drawn from the match seed and its player id and kept within what its level means: how quickly and how steadily it decides, one citizen more or not in its opening, a somewhat larger or smaller army, its own split of the workforce between food, wood and stone, whether it raises its barracks early, founds its next city before its army is complete, or improves its city before training its army. It also sends some citizens to the second most needed job on a whim, and pauses for a different while after each purchase. The opening minute still looks alike, since everyone starts with the same base and is held back by the same food; after that their scores pull apart. Every match starts from a new seed, so the map, the empires and leaders you meet and their temperaments differ from one match to the next; the debug overlay shows the seed.

## Adding content

### Units

1. Add the variant to `shared/src/commands.rs` (`UnitType` and `UnitType::ALL`, and `UnitType::MILITARY` for a soldier)
2. Add exactly one definition for it to `assets/data/units.roe` (the base stats for each tier). A unit with an attack fights; `bonus_vs` and `vs_buildings` set what it is strong against
3. Give it its marker components in `spawn_unit` in `sim/src/systems/production.rs`
4. Map the sprite in `client/src/presentation.rs`

### Buildings

1. Add the variant to `BuildingType` (and `BuildingType::ALL`)
2. Add exactly one definition for it to `assets/data/buildings.roe`, with its `category` (Civilian, Military or Wonder: the tab it appears under) and, if it waits for an age, its `required_age`
3. Add the component and spawn path in `sim`
4. Add it to `BUILD_MENU` in `client/src/ui/command_card.rs`, and map the sprite in `client/src/render/art.rs`. A wonder has one look for every culture (`tools/art/blender/wonders.py`); any other building has one per culture

### Technologies

Edit `assets/data/techs.roe`. Each technology names the building it is researched at (`researched_at`, a library by default) and may belong to a `line`, a ladder of levels each needing the one before. Effects are summed per player by `Modifiers::compute` (`sim/src/data/game_data.rs`), from their research and the wonders they hold (a wonder's `effects` in `buildings.roe` are the same `shared::Effect`s); the client works them out the same way from the snapshot (`MatchInfo::modifiers`) for its prices and tooltips.

### Saved matches

A save holds the whole match (`sim/src/save.rs`), so it is carried on at once and exactly. A component a unit or building carries from tick to tick goes in the `saved_entity!` list there, and state kept in a resource in `SavedMatch`; a test plays a match and fails on a component that is neither saved nor made again. `AGENTS.md` has the rest ("Saved matches").

### Empires

An empire's file in `assets/data/empires/` gives its `effects` and `starting_resources`, and each leader's `effects`: the same `shared::Effect`s as technologies and wonders, but only ones that last the whole match (`standing_effect` in `sim/src/data/empire_data.rs` refuses the rest). Every player's empire and leader (`shared::Ruler`) is in the match setup for the humans (`SkirmishSetup::rulers`), drawn from the seed by `sim::rulers_of` for the computers, kept on the player and in their snapshot, and counted in `Modifiers::compute`.
