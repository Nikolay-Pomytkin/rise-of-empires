# Conquest campaign

Choose **Conquest** on the main menu. Pick a capital on the atlas or use the arrows beside the empire name. Hover over the banner to see the empire’s bonuses. Compare the two rulers and select a portrait. On a small screen, hover over a portrait to see its battle bonuses.

Choose **Historical** or **Shuffled**, set the battle difficulty and choose **Begin campaign**. To return to an existing campaign, use **Continue** or **Load** in the header. The Conquest victory condition in a single skirmish still means taking every city.

![Historical starting positions with Rome selected](menu/conquest-world.webp)

## Decisions

| Question | Campaign rule |
| --- | --- |
| Where do we play? | A recognizable world, 25–40 territories, over multiple sessions. Pick any playable empire. |
| Where do we start? | Historical homelands by default. Shuffled starts can place an empire anywhere on the board. |
| What lasts? | Territory control, strategic armies and their positions, territorial benefits, unspent cards and tribute. Each real-time battle builds its own towns and troops. |
| How do ages advance? | The world changes age every three completed strategic turns. Battles begin in the world age and allow one advance, up to Information. |
| How many battles? | One attack on a turn. When attacked, choose to defend personally or let the game resolve the defense. |
| Why move armies? | An adjacent army can reinforce a battle. Overwhelming force can take a non-capital without a battle. Capitals are exempt. |
| What awaits on neutral ground? | A free claim, a short objective or a defended stronghold. Show the challenge before the player commits. |
| What happens when a capital falls? | The victor takes the defeated empire's remaining land and the benefits attached to it. The defeated armies disband. |
| What wins? | Control every rival capital. Unclaimed territory is optional. |
| Can a player go back? | Allow manual saves and loads on the world map and in battle. Keep multiple campaigns or try another route from an earlier turn. |

## The first map

The [board](../assets/data/conquest.roe) has 38 territories, nine homelands and 29 neutral provinces. It has 49 land routes and 29 sea lanes. A route means a strategic move. Its endpoints and kind are explicit so the map artist can adjust a coastline without changing the rules. A sea lane on this board does not create a crossing in a battle. The first draft uses all nine nations. A battle only needs the two principal rulers, so the eight-seat skirmish limit does not restrict the world map.

Historical starts are deliberately close. In Europe the player can start a war in the first turn, but every capital must have a route to neutral land. Northern Europe connects to Northern America across the North Atlantic, so a French expedition can head north from the Rhine and out to sea without first taking Britain, Spain, Rome or Russia. Shuffled starts instead pick a seeded first site, then prefer provinces as far from their nearest rival as possible, counting land and sea routes equally. Save the resulting seats and keep the original capital markers even if ownership changes.

Shuffled starts reject a draw that blocks off neutral ground behind another capital. For instance, capitals in both the East Indies and the Central Andes would isolate Australasia. If repeated draws cannot find a valid layout, use the checked homeland sites with the empires randomly reassigned.

Each territory has a challenge for when it starts neutral. Settle supplies the charter and materials to build a second city. Hold gives you four minutes to weather two raids and retain control of your capital. A stronghold needs a longer assault. An empire occupying a province always takes precedence over its neutral challenge. Capital sites stay on the map throughout the campaign. If Rome takes Gaul and Spain later captures Gaul, Rome still holds Italy and its other territories. Spain would have to take Italy to annex Rome.

### A first campaign as Rome

1. Look west. Gaul is a rival capital and a direct land invasion. Cross the Mediterranean instead and the Maghreb offers a route to West Africa and the Nile. Or turn north into the Rhine to threaten Gaul from two sides.
2. Click the army in Italy, then hover over the Rhine and select it. The short mission there is to hold a position. Compare the forecast with Gaul. Pick Gaul again and choose **Fight for Gaul** to spend the turn’s attack and deploy. The game saves the expedition before opening the battlefield. If you return to a pending attack, choose **Fight battle**.
3. Select **End turn** to watch rival moves. Choose **Log** to review them. A rival invasion waits for your decision. Fight it yourself or choose **Auto defend** with the displayed chance of holding.
4. On turn three a battle can reach Classical. Even after an advance in that battle, another defense that turn still begins in Ancient. Turn four starts the whole world in Classical and allows Medieval. From turn 22 onward all battles stay in Information.
5. Keep the option to strike directly at enemy capitals. Neutral ground has to earn a detour by changing the next battle, opening a route or protecting a flank.

![Previewing the attack on Gaul from Italy](menu/conquest-expedition.webp)

In this example, France invades Italy from the Rhine on turn nine. Its army in Gaul supports the attack. Rome fortified Italy on the first turn and upgraded it to strength six on turn three. It can fight for its capital or take a 67% chance of holding it automatically.

![The decision to defend Italy or resolve the invasion automatically](menu/conquest-defense.webp)

## What the reference teaches

The original [Rise of Nations manual, pages 30–35](https://steamcdn-a.akamaihd.net/steam/apps/287450/manuals/Manual.PDF#page=17) describes a strategic turn with troop movements, an offensive and possible defensive battles. Different targets produce different objectives. Adjacent forces can help either side. Enough support permits a bloodless capture outside the capital. In that game an overrun can leave a further attack available. Our initial interpretation counts it as the turn's attack.

The [strategic map](https://steamcdn-a.akamaihd.net/steam/apps/287450/manuals/Manual.PDF#page=18) shows what each province offers before you attack. The [economy and armies](https://steamcdn-a.akamaihd.net/steam/apps/287450/manuals/Manual.PDF#page=19) connect rewards to the next decision. A supply center lets its owner field another army. Tribute can pay for stronger borders or negotiations. The [bonus card rules](https://steamcdn-a.akamaihd.net/steam/apps/287450/manuals/Manual.PDF#page=17) separate expendable cards from the resources an empire controls. Our map distinguishes what you can keep in hand from what you have to defend. We also allow a card in a contested neutral mission. The sites, prices, yields and card effects below are our own first balance pass.

The [campaign retrospective](https://www.gamedeveloper.com/design/ruling-the-world-with-rise-of-nations-again-) describes how a shared historical period changes a real-time match. An [independent analysis of the campaign](https://riseofnations-dev.neocities.org/re/conquest) also distinguishes computer-versus-computer outcomes from the battles a player actually enters. Use quick strategic outcomes between rivals. Never run eight hidden real-time matches on the browser thread.

The [campaign manual](https://steamcdn-a.akamaihd.net/steam/apps/287450/manuals/Manual.PDF#page=18) connects tribute to territory strength and describes wonders held across battles. The [strategic map analysis](https://riseofnations-dev.neocities.org/re/conquest-map) describes starting buildings tied to local strength. We use two separate layers so you can inspect a border before invading or plan a route to a distant wonder.

## What could spoil a campaign?

| Risk | First comparison | What to look for |
| --- | --- | --- |
| Early capital attacks dominate | Rome invades Gaul at once, then tries the same opening via the Rhine. | If annexation always beats building support, increase the defensive advantage of a capital before increasing its rewards. |
| Every battle starts the same | Play a neutral settlement, a frontier defense and a capital invasion in one age. | The player should have a different first priority each time, even with the same Library choices. |
| The campaign finishes too early or drags on | Record the turn of the last capital capture, the number of battles played by hand and how long an uncontested move takes. | Turn 22 starts Information. A strong early finish is fine. A long closing stretch with only cleanup remaining is a warning. |
| Defending becomes a chore | Stage two incoming attacks after a hard offensive. | Show the likely loss and explain which forces can help before offering automatic defense. Keep a link to each result on the world map. |
| One campaign corrupts another | Save before invading. Win and save again, then load the first file and lose. | The two files must resume with their own territories, clock and armies, and neither can overwrite a skirmish save. |

## Playing a turn

The top bar shows tribute and income, armies and capacity, and how many capitals you hold. Hover over your ruler to check battle bonuses. The turn indicator shows when the next age begins. When space is tight, hover over its diamonds to read the forecast.

![Starting a campaign as Elizabeth I](menu/conquest-hud.webp)

Click your army on the map. Hover over a reachable province to trace one curved route, gold for an attack or blue for a friendly march. Sea crossings are dashed. Move the pointer away to hide the route. The **Routes** list also lets you pick an army and find destinations outside the current view.

![Hovering over Siberia after choosing the army in Western Russia](menu/conquest-route.webp)

Click the destination or drag the army there to inspect the order. Check the objective, reward and starting troops before you confirm. Scroll to zoom and drag anywhere away from your army to pan. The compass button shows the world and the crown returns to your capital. Each supporting army adds two strength to its side. Red arrows warn of an incoming invasion.

![A voyage from Japan to Korea](menu/conquest-sea.webp)

Each turn gives you one attack and one move through connected friendly provinces. A free claim and a three-to-one overrun each spend the attack. An unsuccessful expedition disbands the attacking army. An empire that loses its last army regroups at its capital. Capturing an original capital still held by its founder annexes the whole empire. Holding all nine capitals wins immediately, even with other land still independent.

### Watching a turn

The camera follows your army along the route, then the province changes color if you take it. The world view shows rival moves in order. An invasion of your territory brings the camera back to the threatened province and waits for a decision.

Choose **Skip**, **Space** or **Esc** to jump to the next decision. **Log → Skip turn animations** switches to immediate results for this session. The campaign resolves orders before playback, so skipping or loading a checkpoint never repeats an order.

![Britain crosses the Atlantic and the other empires take their turns](menu/conquest-turn.webp)

### Province income

**Rewards** shows a resource icon and the amount per minute. The small red and gold card marks a one-time prize. Hover over a province for details. Switch to **Orders** to compare nearby missions and moves. Zoom in if names overlap at world scale.

All 38 provinces supply their current owners, including capitals and land inherited through annexation. Both sides receive their own income throughout each real-time battle, up to normal storage limits. A neutral opponent has no holdings. These supplies stack, transfer with ownership and remain separate from the tribute paid at the end of a strategic turn.

| Goods | Extra income each minute per province |
| --- | --- |
| Grain, Fish | 10 food |
| Timber | 10 wood |
| Marble, Iron | 8 stone |
| Silk, Spices, Furs, Silver | 6 gold |
| Books, Papyrus | 4 knowledge |

Hover over **Battle income / min** to see which provinces are supplying you. Hover over the troop comparison to see each side’s rates before committing. During battle, hover over a resource in the top bar to see the share coming from your provinces. For example, Rome starts with marble in Italy. Taking the Rhine doubles its stone income from 8 to 16 per minute. Taking Gaul instead adds 10 food per minute.

![Britain earns 20 gold per minute in total, including six from the Furs in Northern America](menu/conquest-province-income.webp)

### Campaign cards

Each of the four cards has six fixed sites. The first time you take a marked province directly, you get its card. Free claims and overruns count. Starting at a site or inheriting it in an annexation gives no card. The card stays in your hand even if you lose the territory. Recapturing it never pays a second time.

For example, Britain can claim Northern America on turn one and use the Reinforcements card on the Atlantic Coast on turn two.

You may also spend **12 tribute** on a random card once per strategic turn, outside a pending battle. That costs the same as recruiting an army. Loading an earlier save on the same turn gives the same draw. The hand shows where each card came from.

![Choosing Reinforcements earned in Northern America for the Atlantic Coast expedition](menu/conquest-cards.webp)

| Card | Effect |
| --- | --- |
| Reinforcements | Start with two additional soldiers. |
| Provisions | Start with 150 extra food and 150 extra wood. |
| Engineers | Start with 150 extra stone, or build a free fort immediately in an unfortified province you control. |
| Convoy | Start with a warship on a sea route or 100 extra gold on a land route. |

Open **Cards** to see the hand. For an attack or a manual defense, select one battle card and check the preview. You can remove it or swap it before choosing **Fight**. A loss or draw still uses the card. **Auto defend** uses no cards. A saved battle keeps its original bonus and resumes with the troops and supplies you had left.

![The compact battle preview shows six soldiers and a Remove card button](menu/conquest-reserved.webp)

### Province strength

Open **Orders** to compare local defenses. A held province starts at strength one. An original capital site adds two and a Bastion adds one. An independent stronghold starts at three, plus a possible Bastion. Claims and short neutral missions keep their own objectives.

Select a province you own. **Fortify** adds two levels for 8 tribute or an Engineers card. **Upgrade** then adds one level for 12 tribute, up to six. Each level counts toward the defense forecast. Armies and reinforcements affect the fight separately. Capturing a province breaks its fort and upgrades. Provinces inherited through a capital keep theirs.

The defender starts with the following buildings in addition to the city. Later levels include earlier buildings once the world reaches the required age.

| Strength | Building added | Earliest world age |
| --- | --- | --- |
| 2 | Barracks | Ancient |
| 3 | Library | Ancient |
| 4 | Farm | Ancient |
| 5 | Temple | Classical |
| 6 | Castle | Medieval |

Only the province under attack supplies these buildings. A cramped coastline can leave no legal site for a building. In that case the defender gets its construction materials. A later age advance during the fight does not grant more buildings.

![Rome’s starting buildings in the Medieval defense of Italy](menu/conquest-stronghold.webp)

### World wonders

Open **Wonders** to locate the nine sites. Switching back restores your local view unless you moved the camera. Hold a site to receive its bonus at the start of every subsequent real-time attack and defense, anywhere in the world. The same rules apply to rivals. You can take several bonuses into battle alongside a card. Hover over the troop forecast to inspect both sides. Automatic outcomes use the strategic strength forecast alone.

![Wonder locations and opening bonuses](menu/conquest-wonders.webp)

![The Maghreb preview at 840 × 560](menu/conquest-route-compact.webp)

| Province | Wonder | Starting bonus |
| --- | --- | --- |
| Maghreb | Harbours of Carthage | 100 wood |
| Nile Valley | Great Lighthouse | 1 scout |
| Persia | Gates of Persepolis | 1 archer |
| Indian subcontinent | Nalanda | 50 knowledge |
| Mainland Southeast Asia | Angkor Wat | 1 citizen |
| Eastern Steppe | Orkhon Monuments | 1 cavalry |
| Southern Africa | Great Zimbabwe | 100 gold |
| Mesoamerica | Chichén Itzá | 100 stone |
| Central Andes | Machu Picchu | 100 food |

The bonus follows the province when its owner changes, including through annexation. A wonder built by citizens during a battle lasts only for that battle.

### First balance pass

| Decision | Current rule |
| --- | --- |
| Treasury | Begin with 8 tribute. Each round pays 4 plus 1 per province and 2 per Trade province. |
| Recruit | Spend 12 tribute for an army. Each province holds one. Your limit starts at two and increases by one per Supply province. |
| Fortify | Spend 8 tribute to add two defense here. Bastion provinces add one defense. |
| Strength | An army contributes two, as does each adjacent reinforcing army. A held province has one base defense and a capital adds two. |
| Enter battle | The strength forecast changes the soldiers deployed at the start. Towns, units, resources and ongoing research are local to the battle. |
| Missile draw | The final launch takes precedence over battle objectives. A draw spends the attack and leaves armies, forts and ownership unchanged. On defense the remaining rivals finish their turns. |
| Auto defend | The displayed percentage applies to automatic resolution only. The seeded outcome survives a reload. |
| Rival pressure | Rivals wait two full turns before attacking empires and six before attacking capitals. You face at most one invasion in a round, followed by a round without an invasion. |

The [strategic rules](../sim/src/conquest/strategy.rs) use empire IDs. The [battle](../sim/src/conquest/encounter.rs) always gives seat one to the human, including during a defense. Each battle sets its starting and final ages through the same rules as a custom match. The campaign chooses the rulers, terrain, deployment and objective. Skirmish settings stay separate. The match server and ordinary skirmishes never receive a campaign.

## Reviewing a finished campaign

Take the last rival capital or lose your own to open the campaign summary. After a real-time battle, choose **Campaign summary** on the battle result. A campaign that ends on the map goes straight to the summary.

- **Pause** the replay, drag the timeline or choose a highlight to see the borders at that moment. A crown marks a capital. When a capital falls, the other provinces it brings with it light up in the same frame. Hover over the highlight to see their names.
- **End** jumps to the final borders. **Replay** returns to the opening map. If you enabled **Skip turn animations**, the summary starts at the end.
- **Review map** opens the final atlas. Choose **Recap** or press **Esc** to return. Neither map inspection nor replay issues orders or changes your checkpoint.
- The totals cover the whole recorded campaign, even while the map is rewound. **Battles won** includes automatic defenses and counts draws as battles. Claims and overruns change territory without counting as battles. **In battle** measures game time in real-time battles.

![A Roman victory after taking all nine capitals](menu/conquest-victory.webp)

Older saves show the final map and the latest campaign log entries. If you continue an older campaign, its replay and battle totals begin with the first newly recorded turn. The summary shows final province count in place of an unknown historical peak.

## Checkpoints

![Loading a named checkpoint or continuing the last campaign](menu/conquest-load.webp)

- **Save** on the map or **Save Game** during a paused battle creates a named checkpoint. Reusing a name creates another slot. The list shows the empire, turn and whether it contains a battle. A saved map returns to the province, army and zoom you were inspecting. A pending battle takes priority.
- **Continue** follows strategic orders, quick saves, enabled autosaves and **Save & Leave**. Beginning another campaign replaces Continue, so name a checkpoint before switching campaigns. Skirmish saves remain separate.
- A tactical checkpoint includes the board, pending expedition, single-player simulation and camera. A battle result must match the expedition, ruler, forces and age limits. Changing the battlefield generator can prevent a battle from resuming. In that case a valid board can still open at the pending expedition, ready to fight it again.
- A battle saved before provincial income was introduced keeps its original economy until that battle ends. Existing cards remain playable even if their province no longer offers one. Future battles use the current holdings.
- A pending battle saves its starting defenses and both sides’ wonders. Older pending battles keep their original setup. Resuming a tactical checkpoint never grants the opening bonuses twice.
- Campaigns live on the device. On desktop, the game replaces the file after writing it beside the previous one. In a browser each slot occupies one local storage entry. If the browser refuses a write, the previous entry remains available.

## Verification before release

Run `cargo test --locked -p sim --lib conquest` for the board, turns, AI decisions, battle rules and deterministic save tests. Run `cargo test --locked -p client conquest::` for the chart, checkpoints and session integration. Check both native and WebAssembly builds.

Play the Rome sequence above at desktop and compact sizes. Reopen a named save from the initial screen, then save during a defensive battle and restart the game. Check that a loaded battle grants no extra starting troops and that committing its result once resumes the interrupted turn. Also try a full browser storage quota, a skirmish after a campaign and a complete human campaign before release.

## Decisions for playtests

- What makes the short objectives worth playing? Test one establishment mission and one short defense before designing more.
- How quickly can a player gain a second army? Should an adjacent force arrive partway through battle, or deploy at the start? What advantage makes an overrun safe?
- Compare an early random card with saving tribute for an army. Watch whether the income from a captured capital and its provinces makes the next victory too easy.
- Compare upgrading a capital with racing to a wonder. Can a player still contest an empire holding several wonders? Try a diplomatic deal or a territory purchase in a later playtest.
- How should a sea invasion feel different from moving over land? Test making the approach determine the battlefield before adding a separate fleet to the world map.
- Can a player follow a rival expansion and identify the next threat before skipping? Compare turn playback with the log.

## Rebuilding the atlas

The atlas projects [Natural Earth countries at 1:50 million](https://www.naturalearthdata.com/downloads/50m-cultural-vectors/50m-admin-0-countries-2/)
onto the 1440 × 612 campaign chart. The high-detail rings drive picking, fills
and the terrain bake at every zoom. The world overview strokes a subset of
those points. Both levels share the same junctions across province borders.

![Close view of the coastline and shared Alpine borders with Gaul selected](menu/conquest-coast.webp)

### Province outlines

Skip this step if you only need to rebuild the WebPs. To change the geography,
edit `tools/art/conquest/provinces.py` and regenerate the checked-in
`client/src/conquest/atlas/world.json`. The script groups countries, checks
the pins, rounds corners without separating neighbors and triangulates the
result. Only the [campaign board](../assets/data/conquest.roe) defines routes.

From the repository root with Python 3.11, run

```sh
python3.11 -m venv target/paint/env
target/paint/env/bin/pip install numpy==2.4.6 shapely==2.1.2
curl -fsSL https://raw.githubusercontent.com/nvkelso/natural-earth-vector/v5.1.2/geojson/ne_50m_admin_0_countries.geojson -o target/paint/countries.geojson
target/paint/env/bin/python tools/art/conquest/provinces.py target/paint/countries.geojson
```

### Relief and miniatures

Run `bash tools/art/conquest/bake.sh` from the repository root with Node, curl,
a C++17 compiler, pkg-config, libpng, libwebp and cwebp installed. The first
run caches zoom 5 [Mapzen terrain tiles](https://registry.opendata.aws/terrain-tiles/)
under `target/paint/tiles`. See [data credits](../LICENSING.md#conquest-map-data).

The baker uses the inverse of the chart projection for elevation and 16 samples
per pixel along the shore. It also assembles the miniatures from game sprites.
Commit changes to the WebPs in `client/assets/conquest/` alongside any new
outlines. The game loads these images when you enter Conquest and never
contacts a terrain service. Run `cargo test --locked -p client conquest`
to check the outlines, shared edges, labels and picking.
