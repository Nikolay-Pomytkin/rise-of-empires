# Rise RTS

A real-time strategy game. The simulation is a deterministic Rust core. The playable client is Bevy 0.20, on the desktop and in the browser through WebAssembly.

## Features

- **Deterministic simulation**: fixed tick (default 20 Hz), seeded RNG, stamped commands
- **Snapshot rendering**: the client interpolates visuals from sim snapshots and does not own game state
- **Economy**: food, wood, stone, gold, knowledge and oil; citizens, fishing boats and scholars; production queues and research; a market where every player buys and sells at shared prices that rise and fall with trading
- **Combat**: infantry, archers, cavalry and mounted archers, each strong against another, and catapults and trebuchets to knock down buildings; cities are captured, not razed; win by taking capitals or every city, holding most of the settled land, or raising wonders
- **Fleets**: regular warships fight other ships, while heavy warships lay siege to buildings along the shore
- **Aircraft**: from the Industrial Age, squadrons fly from your airfields to bomb what your army can't get at and to guard what is yours; anti-air guns, riflemen, Destroyers and other squadrons bring them down, and no city is ever taken from the air
- **Wonders**: seventeen huge, one-of-a-kind buildings, two or more for every age after the first, each with a bonus of its own, for the empires to race for
- **Empires and leaders**: nine empires, each with bonuses of its own for the whole match and a little more to start with, under one of two leaders who each add two more or three
- **Computer opponents**: up to 7 AI empires at easy, medium or hard, chosen when setting up a game
- **Match history**: every match played, with its results, graphs of how it went and, for a multiplayer match, a replay to watch; kept by the game's server for a guest, or for an email address signed in with
- **Browser build**: Bevy in a canvas via Trunk. Assets load over HTTP

## Project structure

```
rise/
├── shared/     # IDs, commands, resources, snapshots
├── sim/        # Deterministic simulation and SimRuntime
├── protocol/   # Multiplayer wire protocol
├── server/     # Multiplayer server, accounts, match history and test bot
├── client/     # Bevy 0.20 client (native and WASM)
├── tools/      # headless_sim, replay_runner, random_orders and the website's wiki
├── assets/     # Game data (.roe) and replay fixtures
└── docs/       # Packaging notes and the retired Pixi plan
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

The [main menu](docs/menu/harbor.webp) opens on a random painting and cycles through the ages. Use **← / →** to change paintings, **H** to hold a scene while its animation continues, or **Space** to pause and resume motion. Navigate the menu with **↑ / ↓** and **Enter**, or click an option.

Adjust music, effects and ambience under **Settings → Audio** from the main menu or during a match. [Listen to a one-minute preview and read how the score works](docs/audio.md).

### Multiplayer

Single-player needs no server. For multiplayer, the client connects to the [match server](server/README.md), which runs the match. Choose **Multiplayer** on the main menu, then host a lobby and share its code, or join one.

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

This builds the whole site into `client/dist/`: the landing page from `site/` at `/`, the web game at `/play/`, and the wiki at `/wiki/`. The game is compiled for speed. When the wasm module is over Cloudflare Pages' 25 MiB per-file limit, the build publishes it as ordered 12 MiB parts of that same module. Serve that directory as a static site. CI runs this script and, on `main`, deploys the result to Cloudflare Pages. Pull requests keep the checked site as the `wasm-build` artifact in GitHub Actions without publishing a Pages preview. The landing page reads the latest GitHub Release to fill in its download buttons. The web budget is 400 MB for the compressed game and all assets downloaded during a match. The installed native app can use up to 10 GB including assets, and takes 500 to 600 MB. See [packaging](docs/packaging.md) for measurement instructions.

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

### Single-player Conquest

Choose **Conquest** on the main menu for a campaign across 38 provinces. Select any empire from its capital or cycle through the rulers. Historical starts put the empires in their homelands. Shuffled starts spread them around the world.

Select an army and an adjacent province to preview a battle. You can make one attack each turn and move one army through friendly land. Your armies, tribute, territory and unused bonus cards carry over. The Rewards map shows each province’s income per minute in battle and any card you can earn on capture. You keep the card if you lose the province. Play one in any later battle, spend Engineers to build a fort, or buy a random card with tribute. Watch rival moves on the map or press **Space** to skip to the next decision. Each real-time battle starts fresh in the current world age and allows at most one advance. If the last missile ends the battle in a draw, the attack is spent and both armies stay in place. Take every rival capital to win.

Use **Save** on the map or **Save Game** during a paused battle to keep a checkpoint. Return through **Conquest** to load it. The [campaign guide](docs/conquest.md) covers routes, rewards and a first expedition as Rome.

### Tutorial

**Tutorial** on the main menu lists three parts, played on one map against a rival who never attacks:

1. **The basics** (about 5 minutes): select citizens, farm, cut wood, quarry stone, build a barracks, raise three soldiers and win a first fight.
2. **An empire** (about 5 minutes): a library and its research, a scout, a new age, a second city, a university with scholars, then a market, a merchant at a rare resource and a trade route.
3. **Conquest** (about 5 minutes): a stable, a rally point and a mixed army, a temple to guard home, then the rival's capital, which wins the match.

After each part, go on in the same match or stop. To come back later, start any part from the list: the later ones begin in a town built for them, as the parts before would have left it. Finished parts are ticked off. The first time the game starts, it offers the first part.

The card in the top right corner gives one goal at a time, a gold outline marks the command it needs, and each goal passes by itself once it is met, even if you did it early. The later parts give you what a step costs when you can't pay for it, and the card says what you were given. No other match does that. In the basics you wait for what your town brings in, and get help only once you are short of something and nobody is producing it. If something else is in the way, such as a full population or an army lost, the card says what to do about it. **Skip tutorial** leaves the match to you at any time.

### Controls

- **WASD or arrow keys** pan the map. The camera accelerates briefly and stops quickly when you release the keys.
- **Changing keys**: **Settings → Keys** lists every action with its key. Click one and press the key you want. If that key already does something else, both say so, and you can keep it that way. The arrow beside a changed key takes it back, and **Reset keys** takes back all of them. Esc, Shift, Ctrl, the arrows and the numbers of the control groups stay as they are. The keys below are the ones the game starts with, as a US keyboard prints them. The game goes by where a key is, so on a French keyboard the camera moves with Z, Q, S and D, and attack-move is on Q. It names every key as your keyboard prints it, once you have pressed a key that shows which kind you have
- Use the **mouse wheel or trackpad** to zoom around the point under the cursor. Edge scrolling pauses during the zoom. Near the map boundary, the camera may reach its limit before it can keep that point in place.
- **Pan with the mouse** by moving near a screen edge. To pan down, rest the pointer just above a lower panel or at the exposed bottom edge. A short delay lets you reach a button without moving the map.
- **The top bar** shows resources, the leader and age, population and city limits, rare resources and goals. The gem counts distinct rare resource types. If several sites supply the same type, the site total appears beneath it. Hover over the gem for a summary or click it to scroll through all bonuses. Click the clock on the right to pause. Narrow windows use two rows. During placement, the building and any reason you can’t build there appear below the bar.
- **Crown** is the default HUD. A small box at the bottom left says what is selected: its health, what it is doing and the numbers that matter. The menu beside it holds everything you can press, with a name and a price on each button where there is room. With nothing to press there is no menu, only the box. The minimap and idle buttons are on the right. You can select units and give orders on the ground between them. For a continuous bottom bar with the menu on the left, the map in the middle and the details on the right, choose **Classic** under **Settings → Interface → HUD layout**. The size of each panel is set there too.
- **Control groups**: Ctrl and a number key (⌘ on a Mac works too) makes what you have selected of your own that number's group; the number alone selects the group again, and pressed twice quickly also brings the camera to it. Shift and the number adds the group to the selection; Ctrl, Shift and the number adds the selection to the group. Each group with anyone in it has a tab above the menu, with its number and how many it holds, lit while it is selected: click it to select the group, twice to go there. Units in a castle stay in their group and are selected again once they are out; the dead drop out. Groups last for the match.
- **Minimap**: click or drag to move the camera, right click to move the selection. While a notice says you are under attack, a red ring pulses on it where the fighting is
- **Delete** (Backspace on a Mac) takes back the selected foundation, a building you have laid and not finished yet. **Cancel** in its menu does the same. It is gone at once, and whatever has not been built yet is paid back, less any damage and as far as your stores have room. A piece of wall has a second button for everything still unbuilt of its wall. The key never touches a finished building. With units selected it deletes them, for nothing back.

Choose a 513 × 513 tile map in match settings. The preview shows the generated terrain and starting cities for the selected map, opening and player count.

- **Islands** gives each empire its own island. The seed shapes its headlands and coves. This is the default map.
- **East–West** divides the empires between two continents. A channel winds between them and widens into bays on either shore.
- **North–South** turns the channel to run across the screen.
- **Riverlands** has one or two headwaters. The river can reach the sea on any coast. Ships can sail upriver. Armies can march around the sources or row across once their empire has a dockyard.
- **Inland Sea** has a broad ring of land around a sea with one to four islands.
- **Twin Bays** has two deep inlets on the same, adjacent or opposite coasts. Armies can march across the mainland between them.

The host chooses one opening for everyone on any map. **Random** uses the match seed to choose **Inland** 70% of the time and **Waterside** 30% of the time. Waterside puts water inside the first city's borders. Inland leaves room to grow before reaching water. On Islands, East–West and North–South, research Civic at a library and found your next city towards a coast so you can build a dockyard.

Each map also has its climate, drawn from the match seed: wide stretches of temperate grassland, snowy winter and desert dunes, with their seas colder or more turquoise to match. Temperate land always lies between snow and desert, and on an islands map each island is all one climate. Climate is only looks: it never changes the land, the water, the starts or the resources.

In the wild, forests have 4 to 16 trees and mountain ranges have 3 to 9 peaks. Each peak is three tiles across. Look for a grove of 12 trees near your capital and a foothill just inside your border. Scout beyond it to reveal the other five peaks. A well-placed mine on your side of the border can work all six peaks with 12 workers. It lies outside the capital's Smelter bonus radius. Starting cities have at least 14 dry tiles around them and are spaced at least 50 tiles apart. The generator looks for starts that are about equally far from their rivals, adds trees, mountains and fish where a start has much less than the others, and the match seed decides who gets which. Fish are most plentiful near the coast.

Units find their way around buildings, trees, mountains and lakes (they cross farms). On a road, citizens, soldiers and scouts walk half as fast again, and they take a road when it is only a little out of their way. Without a dockyard they walk on land only: a unit ordered across the sea walks to the nearest shore and stops. Once a player has a finished dockyard, every land unit crosses water, each rowing a little boat of its own. Fishing boats and both kinds of warship sail the water only.

Only ships fight on the water. A land unit rowing strikes nothing and doesn't strike back; sent to attack, it comes ashore first, at the nearest spot it can strike from. Nothing out on the water is worth its while unless it stands on the beach with it in reach (archers can shoot a boat close in), so it never rows out after a ship.

### Economy

Buildings that train units can queue up to 10 orders, including the one in progress. Upgrades share those slots. Research-only buildings hold five orders. Population limits and available scholar seats still apply.

Citizens build everything and work in what they build:

- **Building:** select citizens and choose a building under Civilian, Military or Wonders. Under each picture is the building's name, and its price or what it waits for. Wonders have their names, and in a small window there is room for the pictures alone. Hover over one for details, or expand **Catalog** with the up arrow to compare costs and requirements. Pick a building in either view and click the map. That lays a foundation and pays its cost, and the selected citizens build it, faster with more builders: some kneel and saw planks, sawdust falling, others hammer at a trestle.
- **Where you can build:** on dry land, inside your borders, and clear of other buildings and resources. Castles, barracks and other military buildings can stand outside city districts. For buildings that require a city, only the centre needs to be inside its district. Buildings snap to half tiles. The placement ghost turns red and says why when a spot is refused.
  - **[Plan a building](docs/city-planning/README.md).** Gold lines preview its streets on explored ground. Green outlines mark workplaces that would gain a bonus. The placement panel shows jobs, estimated output at full staffing and progress toward the next city size. The route can change as new obstacles appear.
  - **Inspect a city.** Select your city and click **Overview** for local employment, bonuses and workplace output per minute. Assigned workers include those on the way. Only workers who have arrived contribute to current output. Estimates are before storage limits and exclude trade, fishing and empire-wide income. Outlying workplaces appear under the city holding the land, but only distinct types inside the dashed circle count toward growth.
- **Worker buildings:** citizens who finish a Farm, Lumber Camp or Mine stay on as its workers (woodcutters swing axes, miners pickaxes, and farmers sow the field while it grows and mow it with scythes once it is ripe), and finishing one gives you its first load: 30 food, wood or stone (up to your storage). Right click a building with citizens to send them to build or work there. Resources never run out.
  - **Farm** (3 by 3 tiles, in a city, at most 6 per city, paid in wood): food, 2 workers. While it is worked, its field goes through the seasons: bare earth, shoots, a green crop, ripe, harvested and round again, faster with both workers (wheat in European and Mediterranean fields, with vines at the back of a Mediterranean one; rice paddies in Asian ones).
  - **Lumber Camp** (next to a forest, paid in food): wood. When laid it claims up to 9 free trees within 6 tiles that a woodcutter can get to, one woodcutter per tree, so its capacity depends on the forest; each woodcutter adds 24 wood a minute.
  - **Mine** (next to a mountain): stone. When laid it claims up to 9 free peaks within 7 tiles (a mountain has 3 to 9). Each peak takes two quarrymen, or one where there is no room for a second; each quarryman adds 18 stone a minute. A peak nobody can stand beside, in the middle of a range or shut in by others, isn't claimed.
  - The trees or peaks a camp or mine would claim turn red while you place it. Hover or select a workplace to see its workers over its capacity above it.
- **Idle citizens find work:** a citizen that has stood idle for 15 seconds (no job, not walking anywhere) goes to the nearest of your buildings that can use it: a site under construction, or a Farm, Lumber Camp, Mine or Oil Well with a free place. If there is none it looks again every second. Without a dockyard it only looks on its own stretch of land.
- **Library:** advances the age (see [Ages and eras](#ages-and-eras)), and researches four lines with a level for every age, each level needing its age. Its card shows research in pictures: a tile for each line's next level and one for the next age, with what it does, what it costs or waits for, and a mark for every level of the line. Click a tile to order it. A pale edge means you can order it now, red rising over the picture that you are short of resources, a padlock that it waits for something else, and an hourglass that it is queued; what is under way fills up from the left. The **Tree** button opens everything there is to research over the map, a row per line and a column per age. Hover a picture for what it needs and, for an age, what it opens. A click orders there too, and the button or Esc closes the tree. Every other building that researches shows its upgrades the same way. A library researches one thing at a time, but your libraries share what you order: it goes to the one with the shortest queue, wherever you ordered it, and a library with nothing to do takes what is waiting in another. So with two libraries, two things are researched at once. The same holds for any other buildings of one kind that research (two temples, two barracks); units are trained where you order them.
- **Unlocking buildings:** the Small City, farm, lumber camp, mine, barracks, library and dockyard can be built from the start. Some wait for research at a library: Commerce I (Market Days) unlocks the granary, lumber mill and smelter, Science I (Scribes) the university, Military I (Militia Drill) the stable, and Military II (Professional Army, Classical Age) the siege factory. The rest wait for an age: the market, temple, walls and gates for the Classical Age, the castle for the Medieval Age, the oil well and refinery for the Industrial Age, and each wonder for its own. A locked building is greyed out in the build menu, saying what it needs, and a research's tooltip says what it unlocks.
  - **Military:** the population cap rises by 10 a level, and units train faster.
  - **Civic:** one more city allowed at each of the first five levels, and borders reach further at every level.
  - **Commerce:** store more of each resource, more at each level. From the second level on, taxes rise by 15% a level as well: gold for the land inside your borders, without a temple.
  - **Science:** all research, ages included, costs and takes 10% less at each of the first three levels and 5% less at each after.
- **City improvements** become available at every town center in the Classical Age. Masonry speeds up construction by 25%. Better Tools raises food, wood and stone production from workers and fishing boats by 10%. Both upgrades benefit your whole empire and share the citizen training queue. Neither counts toward advancing an age.
- **Population cap:** 30 in the first age, more with each age advanced at the library (`population_cap` per age in `assets/data/techs.roe`), and more with Military research and some wonders.
- **Other buildings:** a city trains citizens, the Barracks infantry, archers and scouts, the Stable cavalry and mounted archers, and the Siege Factory catapults and trebuchets. A citizen costs 50 food plus 1 for every citizen you have ordered before it (a cancelled one gives its place back).
- **Scouts** (barracks, 50 food): quick and far-sighted (a scout sees 12 tiles, a citizen 7), and spared attrition, so they can look inside other borders. Select scouts and press **E**, or the Explore button, to send them exploring by themselves. A scout keeps making for somewhere it can reach from which it will see ground you have not, going round water and whatever stands in the way, until you give it another order or there is nothing left it can find. Without a dockyard that is its own stretch of land; with one it rows out to the rest of the map. Scouts sent together go different ways.
- **Ancient ruins** lie beyond starting sight. Look for pale stone columns and a coffer. Right-click the site with a land unit selected. The first arrival takes up to 25 food and 25 wood, limited by storage. Exploring scouts will detour up to 24 steps to investigate discovered sites. Walls go around known ruins. A foundation over undiscovered ruins clears the site without a reward. If a rival searches one out of sight, you only learn it is empty when you see it again.
- **Borders:** each city claims the land within 22 tiles, further with Civic research. Enemy units inside your borders lose 1 HP a second (attrition), except scouts, and except while they are fighting within reach of their enemy (otherwise an army besieging a city would wear away before it fell).
- **City limit:** one city, the one you start with (one still going up counts too), until you research Civic at a library: each of its first five levels allows one more. The Spanish may have one more from the start, and whoever holds the Hagia Sophia two more.
- **City names:** every city has a name, on a plaque under its buildings and as the title of its panel. An empire's first city is named for one of its historical capitals (Moscow, Kyoto, Chang'an, Roma, ...); each city it founds after that takes one of its other cities' names, drawn at random and never repeated.
- **Cities** reserve a 5×5 lot from foundation onward. Select one to see its 13-tile district, farm count and progress toward the next size. The district also appears while placing a city building.
- **City growth** starts with a Small City. From the Medieval Age, five distinct local building types make a Large City. From the Industrial Age, nine make a Major City. Only completed, settled buildings count. Walls, gates and the city itself are excluded. Shared ground goes to the nearest city of the owner. Losing a type can shrink the city. Size changes the city's appearance and shelter capacity. Its footprint stays the same.
- **Town Bell** calls the nearest citizens in a settled city's district to shelter. Select the city and ring the bell beside Train Citizen. Small, Large and Major cities hold 4, 6 and 8 citizens. Builders and repair crews stay on the job. Citizens must reach the city to be safe. They stop earning while away, and the city gains 1 armor while anyone is inside. **All Clear** cancels the call, lets people out and sends them back to their old workplaces where space remains.
- **Roads** lay themselves: every finished building except walls and gates gets a ring of road on the free ground round it (round the whole block where buildings stand side by side), and a road joins each building inside your borders to your nearest city, sharing the way with the roads already there. Roads go round water, buildings, trees and peaks, never block anything, and move when you build over them. The whole road carries the same movement bonus, including the worn ground beside buildings. Paving surrounds major buildings and follows their routes to the city. It changes from sandstone to cobbles, brick and finally asphalt as the landowner advances. Farm, lumber camp, mine, oil well and trade routes use country lanes unless they share a street. These progress from earth to grit, gravel and narrow unmarked asphalt. [Compare all four eras](docs/visual-roadmap.md#streets-and-country-lanes).
- **Granary, Lumber Mill and Smelter** (one each per city): farms, lumber camps or mines inside the same city produce 25% more. Each also stores 300 more of its resource, and researches four upgrades, one every other age, that raise that bonus to 50%, 75%, 125% and 175%. An upgrade researched at one granary counts for every granary you have, so each city still needs its own.
- **Dockyard** (on the shore, with open water along one side): trains fishing boats (60 wood), Triremes (140 wood, 60 gold) and War Galleys (240 wood, 110 gold) from Antiquity. Once finished it lets every land unit row across water. Stores 200 more gold. Right click a fish site with fishing boats to send them fishing: each casts its nets at a site of its own (boats sent together spread over the nearby fish) and stays there, netting 24 food and 12 gold a minute.
- **Market** (one per city, from the Classical Age): buys and sells resources, trains caravans and merchants and stores 300 more gold. Food, wood, stone and (from the Industrial Age) oil are traded 100 at a time for gold, at prices every player shares: food and wood start at 100 gold a lot, stone at 120, oil at 150. Each lot bought raises that price 3% for everyone and each lot sold lowers it 3%, and between trades it creeps back a gold every 5 seconds. Buying costs 30% over the price and selling pays 30% under it, so trading back and forth loses gold. A trade needs room in storage for what it brings. Each finished, settled city supports one caravan, including the capital. All markets share those places. Idle and queued caravans count too. Losing a city leaves existing caravans in play and excess orders waiting for space. A caravan, a mule and cart, walks between different cities or their markets and is paid in gold at each end, more the farther apart they are (with the square of the distance: 3 gold a trip at 30 tiles, 12 at 60, at most 50). A new caravan sets out for your farthest city; right click another city or its market with caravans to set their route, and any other order ends their trading. Select a caravan to see your active routes in red, with its own route brighter. The panel names both cities in travel order and shows the gold per trip. Select a market to see just its connections, or a town center for all routes in its city. Caravans don't fight. Once you have a dockyard they row across water, so cities on other islands trade too. On land with no fish, trade and taxes are how most gold comes in.
- **Merchants and rare resources:** sixteen rare resources (horses, salt, silk, ...) lie in sites over the map, each with a bonus for whoever holds it. Merchants (50 food, 40 gold, trained at a market) hold one by camping there: select them and right click the site. Up to four empires can share a site, one merchant each. The merchant reserves its place when it sets out. While one of yours is there, the bonus counts for your whole empire, once however many sites you hold, and each merchant brings in some of the resource every minute, 25% more inside your own borders. A site is an unmarked outcrop until you reach the age that reveals it. Every start has two near it (`assets/data/rares.roe`).
- **Temple** (one per city, from the Classical Age): pushes its city's border 2 tiles out, and while it stands the city shoots two arrows every 2 seconds at the nearest enemy unit within 6 tiles of its walls. **Religion**, researched there, adds to the border, the reach and the hit points of every city. **Taxation**, also there, pays gold every minute for the land inside your borders.
- **University** (one per city): trains scholars (50 food, 40 wood), who go inside and stay there, each producing 12 knowledge a minute, up to 6. Stores 300 more knowledge. **Let out** turns them out as citizens, who work, build and fight back like any other; the selection panel still calls them scholars. **Call back** on a university, or a right click on one with them selected, sends them back in while it has a place nobody is being trained for, and they are scholars again.
- **Oil Well** (right on an oil seep, from the Industrial Age): up to 5 citizens each pump 15 oil a minute, and it stores 200 more. Every start has a pair of seeps inside its borders, beyond its city, and more lie scattered over the open land.
- **Refinery** (one per city, from the Industrial Age, once you have an oil well): the oil wells anywhere on its city's lands, out to the borders, pump 25% more. It stores 300 more oil, and its two upgrades raise the bonus to 50% and 100%, in every city with a refinery.
- **Airfield** (one per city, from the Industrial Age, once you have an oil well; 300 wood, 200 stone, 100 gold): trains squadrons and is home to 3 of them. See [Aircraft](#aircraft).
- **Anti-Air Gun** (from the Industrial Age; 80 wood, 120 stone): shoots at the nearest aircraft within 9 tiles, and at nothing else. From the Modern Age it hits harder and reaches 11. Selected, it shows how far.
- **Missile Silo** (Modern Age, General Staff, one per city) costs 600 stone, 400 gold and 200 oil. See [Nuclear strikes](#nuclear-strikes).
- **Gold, knowledge and oil** pay for later research and units: knowledge from the Classical Age's Library research and the Medieval Age's advance on, gold from the Gunpowder Age's (and for warships, merchants and most wonders), oil from the Modern Age's and for the Modern era's soldiers.
- **Storage:** each city stores 500 each of food, wood and stone and 300 each of gold, knowledge and oil, plus what every age reached and Commerce research add. Whatever workers produce past the limit is lost. What you get back for a cancelled unit or research is paid in full, past the limit too; for a foundation you take back, only as far as your stores have room.
- **Resource bar** (top left): each resource's stock, its limit, and what comes in per minute (from your workers, and from a wonder that pays one). It turns red when full. Hover an icon for its name and details.
- **Prices** in the menu are written with the resource bar's icons (a sheaf for food, logs for wood, ...) rather than words; an amount you are short of is red, and the tooltip says how much more you need.
- **Limits** (top right): your population and its cap, and your cities and the city limit. Each turns red when reached; hover for how to raise it.
- **Empires panel** (bottom right, above the bar): each empire on a band of its colour, with who plays it, its age (I, II, III, ...) and its score; who is out of the match, in a territory match each empire's share of the settled land, or how long until it wins, and in a wonders match how many of the six wonders it holds. Hover a row for the breakdown: 10 per unit of population, 5 more per soldier or warship, 1 per 10 resources spent on finished buildings, 1 per 2 resources a minute of income, 1 per 10 resources in store, 150 per age advanced and 30 per technology.
- **Stats** live in `assets/data/buildings.roe`.

### Ages and eras

Eight ages, as in Rise of Nations: Ancient (the default start), Classical, Medieval, Gunpowder, Enlightenment, Industrial, Modern and Information. Every two ages make an era (Antiquity, the Middle Ages, the Industrial era and the Modern era), which is the look of your buildings, soldiers, citizens and roads. Antiquity and the Middle Ages have a look per culture. The Industrial and Modern eras keep one for soldiers and for a city's main buildings (town center, library, university, market and temple). The rest looks the same everywhere: brick, slate and cast iron, then concrete, steel and glass, with ironclads, then tanks and destroyers, and citizens who work with the tools of their day (bow saws and sledges, then chainsaws and jackhammers). From the Industrial era riflemen, dragoons and castles fire bullets, and guns and warships shells.

- **Advancing:** at a library, one age after another. Finish the current level of any three of the four Library tracks to unlock the next age. You can return to the fourth track later, completing its earlier levels in order. Only current-age levels count. Pay the advance cost at the Library when you're ready. Each age raises the population cap and storage, and opens the next level of every Library line; the tooltip lists what an age opens.
- **News:** everyone is told when any empire reaches an age, and louder when it enters a new era.
- **Library projects** unlock in the Information Age when all 32 levels of Military, Civic, Commerce and Science are complete. Finish any skipped levels. Other buildings’ upgrades are optional. The four projects replace the tracks on the card and have their own row in the Tree. Research each once in any order, with the usual Science discounts.
  - **Strategic Shield** cuts damage to your cities and buildings from enemy bombs and nuclear strikes by 75%. It leaves troops in the open exposed. Missiles still count against the shared launch limit.
  - **World Federation** settles captured buildings immediately, including those already assimilating. Town centers and wonders keep their usual countdowns.
  - **Global Prosperity** raises output from workplaces, fishing boats and camped merchants by 25% after other bonuses. Storage limits still apply.
  - **Automation** halves unit training time after other bonuses, including the time left on orders already underway.
- **Unit upgrades:** soldiers, scouts, siege engines and warships have a tier each era (Hoplite, Pikeman, Fusilier, Infantry; Horseman, Knight, Cuirassier, Tank; Catapult, Bombard, Field Gun, Artillery; ...). The next tier is researched where the unit is trained, once its era has come (the barracks, stable, siege factory and dockyard show the next upgrades beside their train buttons), and then every one you have becomes it at once, keeping its share of its hit points, and so does every one you train after. Each tier hits harder, takes more and costs more; the Modern era's runs on oil. A scouts' tier, which only lets them see a tile further and live longer, costs a quarter of a soldiers'. Units go by their tier's name everywhere.
- **Dockyard upgrades:** regular warships (Trireme → Galley → Ironclad → Destroyer) and heavy warships (War Galley → Galleon → Dreadnought → Battleship) advance in the same eras, but you research each line separately.
- **Numbers** live in `assets/data/techs.roe` (eras, ages, research) and `assets/data/units.roe` (every tier).

### Wonders

Seventeen wonders, 6 by 6 tiles each (a city is 5 by 5), under **Wonders** in the build menu. Any empire may build any of them, but there is only one of each in the whole world.

- **Building one:** lay it inside a city once you have reached its age. It costs a great deal and takes long: at most 10 builders count at once (with a full crew, 2½ minutes for a Classical wonder, 4 for a Medieval one, and a minute more for each age after: 9 for an Information Age one). You may have one foundation of each wonder at a time. A price bigger than you can store says so on its button: research Commerce or found another city first.
- **Requirements:** ten wonders ask for something more before their foundation may be laid: the Hanging Gardens a granary and 6 farms, the Great Library a library in 2 of your cities, the Terracotta Army 20 soldiers, the Great Wall 40 pieces of wall (gates count), the Hagia Sophia a temple in 2 of your cities, the Grand Bazaar 2 trade roads, the Royal Observatory 8 scholars, the Eiffel Tower 2 oil wells, the Kremlin 3 castles and the Large Hadron Collider a university in 3 of your cities. So do a few ordinary buildings: the stable, siege factory and castle a barracks, the refinery an oil well. Only buildings standing finished count, and units alive, wherever they are. It is asked once, when you lay the foundation: what you lose afterwards neither stops the work nor takes the wonder away. A building's button lists what it requires, ticked off as you get it, with how far along you are ("6 farms (4 of 6)"); a right click on it pins that list on screen (see Goals). Requirements are on unless you switch them off on the match settings screen or in the lobby (`requires` in `assets/data/buildings.roe`).
- **The race:** everyone is told when a wonder is begun and when it is finished. If two empires build the same one, the first to finish keeps it; everyone else's foundation of it is lost, with nothing paid back. Cancel yours before that and you get back what was not built. Once it stands, nobody else may lay it.
- **Seen by all:** a finished wonder shows through the fog of war to everyone, with the land right round it.
- **Safe:** a finished wonder can't be attacked. It changes hands only with its city, and its bonus goes to the new owner once the city has assimilated. A foundation can be attacked like any building.

| Wonder | Age | Cost | Bonus while you hold it |
|---|---|---|---|
| Hanging Gardens | Classical | 500 food, 600 wood, 400 stone | Farms and fishing boats bring in 25% more food; +10 population |
| Great Library | Classical | 400 wood, 700 stone, 200 knowledge | Research costs 25% less and takes 25% less time; +20 knowledge a minute |
| Colossus | Classical | 600 wood, 700 stone, 100 gold | +80 gold a minute |
| Great Pyramid | Medieval | 800 food, 600 wood, 1000 stone, 150 gold | +40 population |
| Terracotta Army | Medieval | 600 food, 800 wood, 800 stone, 300 gold | A free infantryman every 30 seconds while there is room under the population cap; units train 25% faster |
| Great Wall | Medieval | 400 food, 500 wood, 1000 stone, 200 gold | Borders reach 5 tiles further; enemies on your land lose 3 HP a second instead of 1 |
| Hagia Sophia | Medieval | 600 food, 700 wood, 900 stone, 200 gold | 2 more cities allowed; buildings go up 30% faster |
| Taj Mahal | Gunpowder | 800 food, 700 wood, 1200 stone, 600 gold | +120 gold a minute; +300 storage of each resource |
| Grand Bazaar | Gunpowder | 700 food, 1100 wood, 900 stone, 500 gold | Caravans are paid 50% more for every trip |
| Royal Observatory | Enlightenment | 900 food, 1100 wood, 1300 stone, 600 gold, 700 knowledge | +40 knowledge a minute; scholars bring in 25% more |
| Versailles | Enlightenment | 1200 food, 1000 wood, 1300 stone, 900 gold | Wounded units inside your borders heal 2 more HP a second, unless fighting |
| Eiffel Tower | Industrial | 1000 food, 1200 wood, 1600 stone, 1200 gold, 600 knowledge | Oil wells bring in 30% more; borders reach 3 tiles further |
| Statue of Liberty | Industrial | 1500 food, 1000 wood, 1700 stone, 1400 gold | Your units take no attrition on anyone else's land |
| Hoover Dam | Modern | 1500 food, 1500 wood, 2200 stone, 1500 gold, 600 oil | Workers, scholars and fishing boats bring in 15% more |
| Kremlin | Modern | 1800 food, 1400 wood, 2000 stone, 1500 gold, 800 oil | Enemies on your land lose 4 more HP a second; +600 storage of each resource |
| Large Hadron Collider | Information | 1400 food, 1400 wood, 2000 stone, 1800 gold, 2000 knowledge, 800 oil | Research costs 30% less and takes 30% less time; +80 knowledge a minute |
| Cosmodrome | Information | 1600 food, 1400 wood, 2000 stone, 2000 gold, 1000 knowledge, 1200 oil | You see the whole map, and it stays explored if you lose it |

The empires panel lists the wonders each empire holds when you hover its row.

### Goals

A match has goals to work toward, each paying a reward the moment you have everything it asks: Settlers (2 cities: 150 food and 150 wood), Three Cities (a race: 200 gold), Standing Army (10 soldiers: 150 food), Trade Route (a trade road: 150 gold), Prospector (a race, 2 rare resources: 200 gold), Fortress (a castle: 200 stone), Growing Nation (a population of 40: 2 citizens) and Wonder Builder (a race, a finished wonder: 300 gold). What a goal asks is counted as a building's requirements are. Resources arrive in full, past the storage limit, and units step out of your capital, past the population cap. A race pays only the first to reach it (players who reach it in the same second share it); every other goal pays each player who gets there, computer opponents too. The goals panel (G, or the flag in the top right corner) lists them, ticked off as you go, and up to three goals (Pin, in the panel) or buildings' requirements (right click a building's button on the build menu) can be pinned, to keep their checklists on screen under the flag; a pin goes by itself once it is met. A notice tells you when a pinned building has everything it asks, and of each goal you reach and each race a rival wins. Goals are on unless switched off on the match settings screen or in the lobby; the tutorial has none (`assets/data/goals.roe`).

### Empires and leaders

You lead one of nine empires under one of its two leaders. The empire sets the look of your buildings and citizens and your cities' names, gives you two bonuses for the whole match and a little more to start with; the leader adds two more, or three. Computer opponents have their empire's and leader's bonuses too. Whom they lead is drawn anew for every match, from the empires nobody else leads and under either leader; only the tutorial's rival is always the same. The numbers are in `assets/data/empires/*.roe`, as `effects` like a technology's.

| Empire | Bonuses | Leaders |
|---|---|---|
| British Empire | +10% wood, taxes up 25%; 100 more food | Elizabeth I: warships +1 armour, 15% faster, archers +10% attack. Victoria: units train 10% faster, caravans paid 10% more |
| Chinese Empire | research 10% cheaper and faster, borders 1 tile further; 100 more stone | Qin Shi Huang: buildings go up 10% faster, archers +1 armour. Wu Zetian: archers +10% attack, 10% faster |
| French Empire | +10% food, cavalry +1 armour; 100 more food | Louis XIV: taxes up 50% (a gold a minute for every 60 land tiles inside your borders, before any Taxation research), 100 more storage of each resource. Napoleon: units train 10% faster, catapults +15% attack |
| Greek City-States | +15% knowledge, caravans paid 15% more; 100 more food | Alexander: cavalry +10% attack, 10% faster, +10% food. Pericles: infantry +1 armour, research 5% cheaper and faster |
| Japanese Shogunate | +10% food, units train 10% faster; 100 more food | Oda Nobunaga: infantry and archers +5% attack. Tokugawa Ieyasu: infantry +1 armour, wounded units heal 1 more HP a second at home |
| Korean Kingdom | +10% knowledge, enemies on your land lose 1 more HP a second; 100 more stone | Sejong: research 3% cheaper and faster, +5% food. Yi Sun-sin: warships +15% attack, +1 armour |
| Roman Empire | +10% stone, buildings go up 10% faster; 100 more stone | Julius Caesar: infantry +10% attack, 10% faster. Augustus: +10% food, borders 1 tile further |
| Russian Empire | +10% wood, enemies on your land lose 2 more HP a second; 100 more wood | Ivan IV: infantry, catapults and trebuchets +10% attack. Peter I: warships +10% attack, buildings go up 10% faster |
| Spanish Empire | taxes up 25%, 1 more city allowed; 100 more food | Isabella I: a level of Religion without the research (temples push borders 1 tile further, the cities they arm shoot 1 tile further, cities have 25% more hit points), scouts 20% faster, and land units 20% faster on water. Philip II: +10 gold a minute, infantry +1 armour |

The warship bonuses of Elizabeth I, Yi Sun-sin and Peter I apply to both regular and heavy warships. An attack bonus is a share of each tier's own attack, rounded to the nearest point (a Hoplite's 6 becomes 7), so it keeps pace as the unit is upgraded.

### Signature units

[Earlier units in action](docs/reviews/signature-units/) · [Modern Age units in action](docs/reviews/modern-signatures/)

Each empire has two signature units. One replaces an earlier military tier and the other replaces tier 4 in the Modern Age. Each signature has its own model, animations and portrait. A gold diamond marks it on training, research and selection cards. Hover for the tradeoff. Use the usual building, hotkey and upgrade. The line keeps its counters and bonuses. The two first-tier replacements are available as soon as the Barracks is ready. For the others, research the upgrade in the table. Advancing the age alone leaves the line unchanged.

| Empire | Signature unit | Replaces | Available with | Change from that tier |
|---|---|---|---|---|
| British | English Longbowman | Archer | Medieval Age · Archers | +0.5 range, −5 HP |
| Chinese | Chu Ko Nu | Archer | Medieval Age · Archers | 5 fewer ticks between shots, −1 attack |
| French | Gendarme | Knight | Medieval Age · Knights | +1 attack, +10 food cost |
| Greek | Greek Hoplite | Hoplite | Ancient Age · tier 1 | +1 armour, −8 HP |
| Japanese | Samurai | Pikeman | Medieval Age · Pikemen | +1 attack, −10 HP |
| Korean | Turtle Ship | Galley | Medieval Age · Galleys | +1 armour, −0.5 range |
| Roman | Legionary | Hoplite | Ancient Age · tier 1 | +6 HP, +5 food cost |
| Russian | Streltsy | Rifleman | Enlightenment Age · Riflemen | +7 HP, −0.5 range |
| Spanish | Tercio Pikeman | Pikeman | Medieval Age · Pikemen | +8 HP, 2 more ticks between attacks |

| Empire | Modern signature | Replaces | Modern Age research | Change from tier 4 |
|---|---|---|---|---|
| British | Churchill Tank | Tank | Tanks | +1 armour, 2 more ticks between attacks |
| Chinese | Type 63 Rocket Artillery | Artillery | Artillery | +4 attack, 8 more ticks between attacks |
| French | Legion Gunner | Machine Gunner | Machine Gunners | +8 HP, 2 more ticks between attacks |
| Greek | Evzone | Infantry | Infantry | +1 attack, +10 food cost |
| Japanese | Yamato Battleship | Battleship | Battleships | +4 attack, −0.5 range |
| Korean | K9 Howitzer | Howitzer | Howitzers | +0.5 range, −1 armour |
| Roman | Bersagliere | Infantry | Infantry | 2 fewer ticks between attacks, −10 HP |
| Russian | T-34 | Tank | Tanks | −15 food cost, −10 HP |
| Spanish | Churruca Destroyer | Destroyer | Destroyers | 3 fewer ticks between main gun shots, −40 HP |

An upgrade changes existing troops and future recruits together. Troops keep their share of health and remaining attack delay, up to the new cooldown. Orders already in the queue keep their price. The next upgrade of the same line ends its earlier specialisation. The Romans and Greeks return to ordinary infantry at tiers 2 and 3 before gaining their Modern Age troops. The other seven empires can field both units together. For example, the British can research Tanks while keeping English Longbowmen at tier 2. Computer opponents follow the same rules. A player without an empire keeps every ordinary tier. Each second is 20 ticks. The numbers in `assets/data/empires/*.roe` are changes to `assets/data/units.roe`.

### Combat

- **Soldiers:** infantry (60 food, 20 wood) and archers (45 food, 35 wood) at the barracks; cavalry (100 food, 30 wood) and mounted archers (80 food, 60 wood) at the stable. Each is strong against another: infantry against cavalry, archers against infantry, cavalry against archers, mounted archers and citizens, and mounted archers against infantry. For the same money, archers beat mounted archers too. Mounted archers keep their distance by themselves: when soldiers who fight hand to hand come near, they ride off while they load, turn and shoot again. From horsemen, who would catch them, they don't run. Told to hold their ground they stay where they are, and then infantry beat them. An army keeps together on the march: riders are about a fifth faster than soldiers on foot, siege engines a little slower. Citizens fight with their tools.
- **Warships:** a regular warship takes 2 population places and is strong against other ships. A heavy warship takes 4, has more hit points and reaches farther. It hits buildings on shore hard, but sails slowly and is vulnerable to a fleet of regular warships and to siege engines on the shore. A Destroyer has guns for aircraft within 6.5 tiles besides its big ones. A Battleship has none, so give it a Destroyer or two for company.
- **Siege engines:** catapults (160 wood, 80 stone) and trebuchets (260 wood, 160 stone) at the siege factory. They pick targets like any soldier, but their stones do several times their attack to a building, half as much again to a ship and only a fraction of it to a person, so they belong behind an army or on a shore to defend. For the same money they bring a building down as fast as infantry do, and from afar. The trebuchet throws from farther than anything else. Both walk a little slower than infantry, are slow to reload, and are easy prey for infantry and cavalry. With a dockyard they row across water like any other land unit.
- **Damage:** a blow does its attack (plus Military research), raised by its bonus against that kind of unit, less the target's armour; never less than 1. Against a building it does a share of its attack (`vs_buildings`): infantry hit buildings hard, cavalry fully, arrows barely. Siege engines and heavy warships do extra damage to buildings. Against a unit with no bonus it does `vs_units` (all of it, except for siege engines and heavy warships). Arrows always hit. Numbers are in `assets/data/units.roe` and armour for buildings in `assets/data/buildings.roe`.
- **Fighting:** idle soldiers take on enemies they see, and go back to where they stood once the fight is over or has drawn them 12 tiles away. A plain move walks past enemies; an attack-move fights on the way; a right click on an enemy fights that one until it falls. Soldiers who have taken on a building by themselves turn on enemy soldiers who strike them or come within 6 tiles, unless a wall is between them. Catapults, trebuchets and heavy warships stay at the building, and so does everyone you ordered to attack it. An attack-move walks round walls while there is a way round, and breaks through where there is none. Soldiers who can't get at a citizen, at work between a mine and the rocks round it, take on somebody else, or the mine.
- **Stances:** how far a soldier goes after an enemy it takes on by itself, set with the three Stance buttons beside the army's orders. **Aggressive**: as far as it takes, and it stays where the fight ends. **Defensive** (what every soldier starts with): up to 12 tiles from where it stood, then it walks back, taking on nobody on the way, not even the enemy it gave up. **Hold ground**: not a step; it strikes only what comes within its reach, also when struck from further off and on an attack-move. A stance lasts until it is changed, whatever else the soldier is ordered, and an order to attack something is always carried out. The selection box shows a soldier's stance.
- **Patrols:** a patrol walks soldiers back and forth between where each stands and its spot in the formation at the place clicked, until they get another order. They fight what they meet as their stance allows and then go on with their round (a defensive one first walks back to where it left its way, if the fight drew it 12 tiles off). An end a soldier can't get to (over the water) is moved to where it had to stop. The route of a selected soldier on patrol is drawn on the map as a dashed line with a flag at the far end.
- **Others:** citizens strike back at whoever hits them, chase at most 6 tiles, then go back to work. Both kinds of warship shoot what comes within reach, and go after what they see only when aggressive. Of the buildings, castles shoot, and so do a city with a finished temple and a gate fitted with arrow slits.
- **Destroyed buildings:** a building brought to nothing is gone, with what it was training. A finished wonder can't be attacked at all.
- **Repair:** right click a damaged building of yours with citizens: they mend it for free, at the pace of construction.
- **Castles** cost 300 wood and 700 stone each. From the Medieval Age, once you have a barracks, you can build as many as you like. The entire 4×4 footprint must fit inside your borders. It shoots arrows at the nearest enemy unit within reach of its walls, two a volley and one more for every soldier inside, up to ten. Right click it with soldiers (infantry, archers, cavalry, mounted archers, scouts) to garrison up to 10: they are safe inside and add arrows; its card's Let out button brings them out round its walls. A castle that falls or is taken lets its garrison out alive and still yours. A castle inside a city district extends the national border by 4 tiles. Only the largest border bonus in each city applies. Near the frontier, a finished castle can extend your border locally by up to 3 tiles into neutral ground. This extra land lasts only while defended by a castle. Another castle cannot extend that limit.
- **Walls and gates** (Military, Classical Age, 6 stone a piece): pick Wall and click two points along your border or a beach in your territory. Your citizens build the line between them, staying on dry land. Gates appear where roads cross and about every ten tiles where both sides are open. Your units walk through your gates; to anyone else a gate is as shut as the wall. A wall is as strong as its pieces (500 hit points, 3 armour) and changes hands with its city.
- **Gate upgrades:** select any finished gate and pay once per tier for your entire empire. A dashed circle previews the range of arrow slits before you buy them. Once upgraded, the selected gate shows its current range as a solid circle. Arrow slits (15 wood and 45 stone) let each gate shoot an arrow of attack 6 every 2½ seconds at enemies within 6 tiles of its walls. Crossbow posts, gun ports and machine-gun nests follow as you advance. New gates inherit your upgrades, and captured gates use their new owner's tier once assimilated.
- **Capture:** a finished city brought to nothing is not destroyed. It passes to whoever struck the last blow, at a third of its health, with all the land that belonged to it and every building of the old owner's on that land, out to the borders. Scholars at work in its university go with it; the soldiers in a castle come out, still the old owner's; squadrons on the ground at an airfield are lost. What the buildings were training is refunded to the old owner. It then **assimilates** for a minute: it trains nothing, researches nothing and can't be repaired, and its old owner can still take it back.
- **Victory**, chosen on the match settings screen or in the lobby:
  - **Capital** (the default): you are out once your capital, taken, has finished assimilating, so you have a minute to take it back.
  - **Conquest**: you are out once a city you lost has finished assimilating and you hold no other.
  - **Territory**: hold 60% of the settled land, with at least 4 cities, for 3 minutes. Settled land is all the land inside anyone's borders. Everyone is told when an empire holds enough of it and sees the time run down. Rivals stop the countdown by taking a city or by settling more land themselves, and the next one starts from 3 minutes. Nobody wins this way before minute 20: a countdown that starts early runs until then. A match with no opponents isn't won by land at all. A city you capture counts towards the 4 once it has assimilated. Losing every city still puts you out. Medium and Hard opponents settle for land in such a match and move to stop your countdown; Easy ones do neither.
  - **Wonders**: the first empire to hold 6 wonders wins, at the moment its sixth is finished; losing every city still puts you out. A city holds one wonder, so six wonders take six cities: your own (Civic research at a library allows five more than the one you start with, and the Hagia Sophia two more) or ones you capture, whose wonders count once the city has assimilated. The empires panel shows how many each empire holds, and everyone is told when an empire is one wonder short.
  - **Classic** combines Capital’s one-minute recapture window with two public countdowns per empire. Solo play is practice and cannot trigger a win. Hold 60% of settled land with at least four settled cities, or hold at least three more finished, settled wonders than the next empire. Each lead needs three minutes in total. Losing it pauses that clock. Regaining it resumes the time left. Land is checked each second and must still qualify at or after minute 20. Wonders are checked every tick. A tie goes to the last empire standing, then land, then wonders. Solo play has no winner. Hover an empire to see its clocks. Leaving a multiplayer seat permanently counts as resigning. Reconnecting within the grace period keeps your seat.

  A player who is out loses the rest of their cities to whoever took the last one, and everything else of theirs is removed. The last empire standing wins. If you lose or resign while at least two rivals are still playing, choose **Keep Watching** to spectate. Once an empire wins, the match ends for everyone. Spectators see the winner on the **Game Finished** screen.

  **Map** on a match's last screen shows how the borders moved: the whole match on one map in 24 seconds or less (it hurries through the minutes in which nothing happened to a city), with each empire's share of the settled land, and who founded and took which city, beside it. Drag the line under it to any moment, step along it with the left and right arrow keys, or hold it with Space. Saved matches keep their borders, so the map of a match carried on goes back to its beginning. (A match saved before the game had this map is remembered from where it was carried on.) In a multiplayer match the map opens once an empire has won, since it shows everyone's land.

  **Resign** on the pause menu gives the match up, after asking: you are out as if conquered, but with no conqueror nobody inherits your empire. Your units and buildings are removed and your land is free again, except a finished wonder, which goes to the rival whose city is nearest. Computer opponents never resign.

Fog of war covers the map. Your units and buildings see around them (`sight` in `assets/data/units.roe` and `assets/data/buildings.roe`). Your own territory, and ground you have seen, stays explored: dimmed, showing terrain and resources but not enemy units or buildings. Ground you have never seen stays covered. In Settings, **Fog of war** switches between slow-moving **Clouds**, an engraved **Atlas** and a dark **Shroud**. Clouds follow the match clock. The two other styles are still. All three show the same ground and units. A finished wonder, anyone's, is always in sight, with the land right round it, and whoever holds the Cosmodrome sees the whole map. The fog's edges fade over a few tiles, following the circles of sight and your borders. Scouts are the quick way to uncover it. The debug readout (F3, or **Settings**) has a "Reveal map" switch.
- **Left click**: select a unit or building. A rival's can be selected too, to look at
- **Drag** to preview your selection with faint rings. Release to select the highlighted units. Shift adds them to your selection.
- **Hold Alt or Option** with units selected to see their orders. A dashed gold line leads to each shared destination, and on through every order that waits after it. A red line leads to a visible enemy under attack. Release the key to hide the guides.
- **Hover** over a target to preview the right-click action. Red brackets briefly mark an attack. Short messages flag full workplaces, garrisons and travel problems.
- **Double-click** one of your units to select every unit of its kind in view: on the screen and not under a panel. Ctrl (or ⌘) and a click does the same. With Shift they join the selection. A double-click on a building selects only that building, so its menu stays open.
- **Shift + click**: add to the selection
- **Event log**: under your resources, a light see-through list of what has just happened: units trained or lost, buildings finished or destroyed, a new workplace's first load, cities founded, research done and ages reached. Lines fade after about fifteen seconds.
- **Idle units**: the round buttons under the minimap's left and right corners find your idle citizens and your idle military (soldiers, scouts and warships standing still; a scout exploring isn't idle). Click one to select the idle unit nearest the middle of the screen, double-click it to select them all; each shows how many there are.
- **Right click**: move; on a rival's unit or building, attack it (a finished wonder can't be attacked, so a right click on one is a move); on one of your buildings, build it, work in it, or (if it is damaged) repair it; with fishing boats, on a fish site, fish there. Units find their way around buildings and water (they walk straight across farms). A group spreads into a formation around the spot, and units never stand on top of each other: idle units step aside for anyone walking through. A small gold diamond marks the destination. By default, four **Compass** points settle inward around it. To use an expanding ring instead, choose **Ripple** under **Move marker** in Settings.
- **Hold Shift** to add orders instead of replacing them: right clicks, the clicks of an attack-move or patrol, and E. Each unit goes on to the next as soon as it is done, with up to 16 waiting. Work that never ends (a farm, fishing, trade, exploring, a patrol) makes way at once, and an order whose target is gone is passed over. The lines Alt shows come up by themselves meanwhile. Any order without Shift, or **S**, drops everything that waits
- **Hold Shift** while placing a building or wall to keep it in hand. Each one is laid and paid for as you click, and the builders put them up one after another. Let go of Shift to put it away
- **S**: stop
- **A**, then left click (soldiers or warships selected): attack-move. They go there, fighting whatever they meet on the way, and stay selected. Right click or Esc puts it away
- **P**, then left click (soldiers or warships selected): patrol. They go back and forth between where they stand and there, and stay selected. Right click or Esc puts it away
- **Stance buttons** (soldiers or warships selected, beside their orders): Aggressive, Defensive, Hold ground, each with what it has them do. The one they all have is lit
- **E** (scouts selected): explore. Press it again, or give any other order, to call them off
- **Esc**: pause; while placing a building, cancel it; in the building catalog, return to the grid on the same tab; with a research tree open, close it. In the browser's full screen Esc stays with the game: to leave full screen, press Esc twice within a second, hold it down for a second or two, or use the button in the top right corner; while a sign-in waits for an emailed code, one press leaves full screen, and never gives the code up. Firefox before 151 and some versions of Safari keep Esc for leaving full screen, and the game can't have it there
- **C** (city selected): train a citizen. Right click the Citizen button to cancel one; its cost is refunded. The ten slots under a building's units are its queue: right click one to cancel what is in it
- **I**, **H** (barracks selected): train infantry, an archer. **V**, **M** (stable selected): train cavalry, a mounted archer
- **Right click** with only a city, barracks or dockyard selected: set its rally point. On the ground (or water, for ships), new units go there; on a farm, lumber camp or mine, new citizens go straight to work (or help build it). Right click the building itself to clear it. A university has none: its scholars stay inside
- **G**: open or close the goals panel (so does the flag in the top right corner)
- **F3**: show or hide the debug readout
- **~** (single-player only): open or close the developer console (Esc also closes it). `give <resource|all> <amount>` adds to your stock, past the storage limit, for example `give gold 500` or `give all 1000`; `age <number|name>` takes you to that age with every Library track up to that level and projects left to research; `fog off` shows the whole map and `fog on` brings the fog of war back (`fog` alone switches between them); `feedback <sentence>` sends a private report with game context; `help` lists the commands, and the up and down arrows recall earlier ones. While it is open the keyboard types into it, so hotkeys and camera keys wait. There is no console in a multiplayer match

**Quick Battle** (main menu) starts straight away, leading a random empire under one of its leaders in a random colour, against the opponents last chosen in match settings.

**Play Game** opens **Empire & Leader** the first time. Compare leaders, choose a colour and continue to **Match Setup**. Click the map to compare six layouts with the same opening and player count. Set the opponents, difficulty, victory condition, building requirements and goals, then choose **Start Game**.

**Match rules** opens the same choices in Match Setup and in a lobby. The host sets them for everyone, including computer opponents. Guests can inspect them. Reset rules restores the defaults.

- Start in Ancient and finish in Information by default. A later start grants all discoveries from earlier ages. Set both ages alike for a single-age game. Territory and Classic require a final age of Medieval or later, and Wonders requires Enlightenment or later, so Civic research can unlock enough cities. Selecting a victory condition or starting age raises the final age if necessary.
- Standard starts with 200 food and 300 wood plus the empire’s bonus. Stocked adds 250 of every resource and Rich adds 500.
- Initial peace is off by default. Choose 5 or 10 minutes to move and build without attacks, attrition or captures. You can prepare missiles during peace and launch them once it ends. The time left appears over the map.
- Normal economy uses the usual rates. Fast doubles regular income from work, fishing, merchants, trade, taxes and tribute. It halves research and advance times, rounding up to a tick. Movement, training, construction, rewards and victory clocks keep their usual pace.

Next time, Play Game goes straight to Match Setup with your last custom choices and a new map seed. **Change** lets you switch rulers. **Load Game** is available on either screen. Loading a save, playing a quick battle or leaving without starting keeps the previous custom choices.

Units behind a building, tree or mountain show through as an outline in their empire's colour.

**Day and night** follow match time. Each ten-minute cycle starts in the morning and gives you seven minutes of daylight, then a minute each of dusk, night and dawn. Shadows move as the sun crosses the map. Lamps come on at dusk and occupied universities show scholars reading. Switch off **Day and night cycle** in Settings to keep the afternoon light.

**Scenery and building effects** brings activity to completed buildings. Horses graze, waterwheels turn and traders show their wares. A drill in your barracks means a unit is in training. You can turn these effects off independently of the day cycle. Turn both off and choose **Shroud** for the simplest rendering. Both preferences are local and can change during a match.

Open **Settings** from the main menu or the pause menu. Choose a fog style under **Graphics**, choose your HUD layout and resize panels under **Interface**, or try the play buttons under **Audio** to hear each channel or the full mix. **Gameplay** covers the camera, autosave, tips and hints. **Privacy** controls usage reports and match history. **Defaults** keeps those two choices. Desktop also has fullscreen under Graphics and update checks under Privacy. Changes save immediately to `rise-rts/settings.ron` in your config folder on desktop or `localStorage` in the browser.

**Match tips** pick up after the last tip you read. In single-player, use the left and right arrow keys to browse, then press Esc or choose **Continue** to start playing. In multiplayer the match keeps running. Use the small arrows on the card to browse while you give orders on the map. **Dismiss** closes the card. Turn off **Tips at match start** on either card or in **Settings → Gameplay**. This leaves in-game hints unchanged.

**Save Game** on the pause menu (Esc) saves a single-player match under a name. **Quick Save**, above it, saves at once with no name to give, into one save of its own, the Quick Save, over whatever was last kept there. The game writes a single-player match into that same save by itself every 5 minutes of play (Autosave in Settings switches this off) for as long as the match is still being played, so after a crash, a closed tab or a lost battle there is a save from shortly before. If the graphics fail in the middle of such a match (the driver restarts, or the browser runs short of memory for them), the game first saves it as it stands, as **Rescued match**. **Load Game**, there or under Play Game on the main menu, lists the saved matches (who you lead, your age, how long the match has run, the map and the opponents, and when it was saved) and carries one on exactly where it was: every unit and building and what it was doing, the opponents' plans, the map you had explored, the camera and your control groups. Saving under a name that is taken replaces that save, after asking; a save can be deleted from either list. On desktop saves are files in `rise-rts/saves/` in the user's local data folder; in the browser they are kept by the browser for the site (`localStorage`), so a match saved in one is not in the other. A newer version of the game carries an older save on when it still can, and says so when it can't. The tutorial and multiplayer matches can't be saved.

### Aircraft

An airfield trains **Biplane Squadrons** (60 food, 140 gold and 60 oil for three planes, which take 3 population places). In the Modern Age, research there turns every one you have into a **Fighter-Bomber Squadron**, and you train those from then on. Squadrons take their orders from their airfield, never one by one: select it, or several, and choose.

- **Raid** (**R**, then left click): every squadron that is ready flies to the place, drops its bombs and comes home. They bomb the enemy building, ship or siege engine nearest where you clicked, within 8 tiles; with none there, the nearest enemy of any other kind. Hold Shift as you click to send one squadron at a time. You can't raid a place you have never seen.
- **Cover** (**C**, then left click): they circle over the place for 45 seconds, fight enemy aircraft that come within 20 tiles of it, go home to rearm and come back, until you move them or call them home (**S**).
- **How far:** Biplanes fly up to 90 tiles from their airfield, Fighter-Bombers up to 230. A ring shows it while you choose a place, with the enemy guns in sight that they would have to pass.
- **Oil:** each flight burns 10 a squadron as it takes off, and takes 30 seconds to rearm from. With none, they stay on the ground.
- **Bombs** are for buildings, ships and siege engines: they do 15% of their attack to soldiers. They never bring a city below a quarter of its hit points, nor touch a finished wonder, so taking a city is for soldiers.
- **At a glance:** a plane stands on the airfield for each squadron at home. A squadron flies with three planes, two or one, as its hit points go.
- **Meeting a raid:** a siren warns you once raiders are within 60 tiles of what they are after, and your squadrons at home go up by themselves if it is within 40 tiles of them.
- **What brings them down:** anti-air guns, other squadrons once their own bombs are gone, Riflemen, Dragoons and what those become, who shoot at aircraft overhead while nobody on the ground keeps them busy, and Destroyers, whose guns for it fire whatever else the ship is doing. No other ship can do anything about them. One gun or one Destroyer lets most of a raid through; two or three together shoot most of it down.
- **Losing an airfield:** the squadrons on the ground are lost with it, whether it is destroyed or captured. Those in the air make for your nearest other airfield with room, or circle for 20 seconds in case one comes free, and are lost.

Medium and Hard opponents fly as well (see below), and put up guns once they know that your squadrons can reach them.

### Nuclear strikes

Research **General Staff** at the Library in the Modern Age. Select citizens and open **Military**. Each city has room for one 3×3 **Missile Silo**. It costs 600 stone, 400 gold and 200 oil. Choose **Prepare** to spend 500 gold, 300 knowledge and 250 oil. After 90 seconds, one missile is ready. It waits for your orders. Computer opponents never launch.

Choose **Target** and click explored ground. The ring shows the area at risk. Click again to move it, or right-click or press **Esc** to cancel. Confirm on the silo with **Launch**. Everyone sees the target and has 12 seconds to move. You cannot recall the missile. Losing a silo destroys its load but leaves a missile in flight. After launch, the silo takes 120 seconds before it can prepare another.

The strike deals 2,400 damage to exposed units and buildings centred within 9 tiles, including your own. Finished wonders are safe. A strike cannot take a city or reduce it below a quarter of its health.

**All empires share a launch limit.** Once an empire reaches the Modern Age, every player sees the remaining count. Start with two more launches than starting empires, with at least five. The final button reads **End match**. Once confirmed, no victory can pre-empt the strike. Only players still in the match at impact draw. Earlier defeats, resignations and departures stand.

### Usage reports

The game tells its own server how it is used, so it can be made better for the people playing it: that it started; what kind of match was begun (its map, its opening, its opponents and their level, its rules, whether it was a quick battle or a custom one, how many people are in it, and the empire and leader you lead); how the match is going, every few minutes (time played, your age, frames a second, the render scale); how it ended (won, lost, drew, resigned or left, and the match's id); how far through the tutorial you got, and how much of it you skipped by starting from a later part; the steps of a multiplayer lobby; when the client crashed or failed to load; a few hardware and display details (the GPU adapter's name, the window's size, the pixel ratio, how many CPU cores there are); and, for the website, how a visitor first arrived (the referring site's hostname and any UTM campaign tags). Each report also carries the game's version, what it runs on (the browser, Windows, macOS or Linux; for the browser game the server notes the browser's family, version and system) and two random numbers: one made anew every time the game starts, and one made once and kept with the settings, which tells the server that two visits were one copy of the game. When the copy has an account key, the report also carries the same one-way SHA-256 hash of that key, and the match's id, so a report can be lined up with a recorded match. Automatic usage reports exclude chat and console input. The server derives a country code (Cloudflare's `CF-IPCountry`), the first language the browser asked for (`Accept-Language`), and a salted one-way hash of the network address, used only to stop abuse and to leave the operator's own traffic out of the figures; it never keeps the address itself. Reports are held for `EVENTS_KEEP_DAYS` (400 days unless set otherwise); samples of how many people were connected at once are aggregate counts kept on the same schedule. The operator reads them on the password-protected `/stats` dashboard. **Usage reports** in Settings switches all of it off: nothing more is sent, and the kept number is thrown away (switching them on again makes a new one). A game built from source without `--release` reports to `localhost`, which is to say nowhere.

Match reports include starting and final ages, starting resources, peace time, economy speed and the winning condition in Classic. Progress and end reports record which features were seen during play, including ruins, sheltered citizens, trade routes, rare resources, signature units, aircraft, missile silos, launches, nuclear draws and the four final Library projects.

Conquest battles are listed separately from ordinary saved matches. Reports from the campaign map include the turn and the type of action, such as starting or resuming a campaign, recruiting armies, improving provinces, capturing land and wonders, earning or using cards, resolving battles and winning or losing a campaign. They omit save names, positions and campaign identifiers.

### Manual feedback

In a single-player match, press **~**, type `feedback <sentence>` and press Enter. For example, `feedback Show a rally marker near the Town Center`. The game sends your text, build information, and a small sample of the current match including its setup and seed, tick, age, resources, population, camera, and selected objects. Leave out personal information. A saved report shows its ID in the console. If the game cannot confirm it was saved, type `retry-feedback` to send the same report again before closing the game. Feedback goes to the game server for private review independently of the Usage reports setting.

### Accounts and match history

Open your **profile** at the bottom of the main menu. The button shows your email address after you sign in. The sidebar shows your account and a separate record for each mode, including matches, wins, time played and your most-played empire. Choose **Manage account** to change your address, sign out or manage your data. In a narrow window, switch between **Match history** and **Stats & account**.

Filter your history by multiplayer or single-player, then select a match to see how it went. The server records multiplayer matches. The game reports a single-player match when you win or lose, or when you leave after at least two minutes. The tutorial stays out of your history. A match opens to its results (the map, the opening, how it is won and the opponents' difficulty; each player's empire, leader, outcome, age, population, army, land, wonders, goals and loot), four graphs of how it went (population, army, land and income, with each age reached marked along the bottom) and, for a multiplayer match, **Watch replay**. The end-of-match screen's **Results** opens the match just played, on your profile.

While the server still has the replay, **Download replay** beside **Watch replay** saves the original match recording (`.rrpl`), not a video. You can download it even if your version of the game can no longer play it.

A replay plays the match again on your computer, from its seed and every order given in it, and checks it against the match as it was played every ten seconds. Its controls, in the menu's place, pause it, play it at half to eight times the speed, start it over and jump along it (ahead by running on as fast as the computer goes, back by starting over), and show the whole map or the match as any one player saw it, with their fog and their resources. A replay plays only in the version of the game that made it and those that play by the same rules: once an update changes the rules, the data or the maps, an older replay stops at the first point it would go differently, and says so.

There is no password. Each copy of the game makes a random key the first time it starts (desktop: `account.ron` beside the settings; browser: the site's `localStorage`), and the server keeps its history to that key: a guest account. **Sign in** on your profile or the Multiplayer screen sends a six-digit code to the address you type; typed back in (or, in the browser, by opening the email's link in that same browser within the code's ten minutes, even after you have left the page) it keeps your history with that address, so another computer or browser signed in to it has the same history. Your profile also changes your address (with a code sent to each address), signs out this copy or every copy, downloads everything the server keeps about you (**Download my data**), and deletes the account (a signed-in account with a code sent to it); in other players' histories you are then "Former player". The key goes only to the game's own server, never to a server typed in on the multiplayer screen. **Match history** in Settings, under Privacy, stops single-player matches being reported. Other players never see your single-player matches; nothing is public. The server's operator can view accounts, match histories, timelines, replays and recent sign-in code logs on the password-protected `/stats` dashboard, to run the server, investigate bugs and balance the game. The server keeps a match's figures for good, and its graphs and replay for 90 days; a guest account unused for a year is removed. The privacy policy, on the website and linked from your profile, says it all in full.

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

## Limits

- Unique buildings in the empire files (Dojo, Academy, ...) are not in the game yet
- There is one Quick Save, whatever match it is of: a new match's first autosave replaces the last match's. A match to keep is saved under a name
- Units plan their way round water, buildings and trees but not round each other, so a large army bunches up at narrow turns
- Arrows, bullets and shells always hit
- Easy opponents build no warships. All opponents build a dockyard only to reach rivals over the sea or to fish for gold
- In multiplayer every client is sent the whole world, enemies in the fog included (the fog is drawn by the client)

## Licensing

Rise of Empires is source-available. The game and server code use
[PolyForm Noncommercial 1.0.0](LICENSE). Original game art and animations use
[CC BY-NC 4.0](LICENSE-ASSETS.txt). You can publish noncommercial forks, host
free noncommercial matches and monetize gameplay videos and streams.

Read [the licensing guide](LICENSING.md) for credits, commercial inquiries,
contributions, earlier versions, the Blender scripts and third-party notices.
