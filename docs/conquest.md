# Conquest campaign

**Draft.** Conquest is a single-player campaign across a world map. The first change covers the board, opening positions, world clock, expedition previews and capture rules. There is no playable menu entry yet. The existing Conquest victory condition still means taking every city in a single skirmish.

## Decisions

| Question | Campaign rule |
| --- | --- |
| Where do we play? | A recognizable world, 25–40 territories, over multiple sessions. Pick any playable empire. |
| Where do we start? | Historical homelands by default. Shuffled starts can place an empire anywhere on the board. |
| What lasts? | Territory control, strategic armies and their positions, territorial benefits and a campaign currency. Each real-time battle builds its own towns and troops. |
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

Each territory has a challenge for when it starts neutral. The proposed short missions are Settle (establish a second city) and Hold (defend an outpost through a raid). A stronghold needs a longer assault. An empire occupying a province always takes precedence over its neutral challenge. Capital sites stay on the map throughout the campaign. If Rome takes Gaul and Spain later captures Gaul, Rome still holds Italy and its other territories. Spain would have to take Italy to annex Rome.

### A first campaign as Rome

1. Look west. Gaul is a rival capital and a direct land invasion. Cross the Mediterranean instead and the Maghreb offers a route to West Africa and the Nile. Or turn north into the Rhine to threaten Gaul from two sides.
2. Pick the Rhine. The short mission there is to hold a position. The battle preview should explain the terrain, stakes, defending strength and neighboring armies before the player commits. The Maghreb instead has a stronghold.
3. End the offensive. Resolve rival moves and let the player deal with incoming attacks. Display the changes to ownership, armies and income before asking for another decision.
4. On turn three a battle can reach Classical. Even after an advance in that battle, another defense that turn still begins in Ancient. Turn four starts the whole world in Classical and allows Medieval. From turn 22 onward all battles stay in Information.
5. Keep the option to strike directly at enemy capitals. Neutral ground has to earn a detour by changing the next battle, opening a route or protecting a flank.

## What the reference teaches

The original [Rise of Nations manual, pages 30–35](https://steamcdn-a.akamaihd.net/steam/apps/287450/manuals/Manual.PDF#page=17) describes a strategic turn with troop movements, an offensive and possible defensive battles. Different targets produce different objectives. Adjacent forces can help either side. Enough support permits a bloodless capture outside the capital. In that game an overrun can leave a further attack available. Our initial interpretation counts it as the turn's attack.

The [strategic map](https://steamcdn-a.akamaihd.net/steam/apps/287450/manuals/Manual.PDF#page=18) shows what each province offers before you attack. The [economy and armies](https://steamcdn-a.akamaihd.net/steam/apps/287450/manuals/Manual.PDF#page=19) connect rewards to the next decision. A supply center lets its owner field another army. Tribute can pay for stronger borders or negotiations. A card can be spent in a particular battle. The useful design test is whether a player can explain why one province is worth a detour. Copying every system at once would make that hard to evaluate.

The [campaign retrospective](https://www.gamedeveloper.com/design/ruling-the-world-with-rise-of-nations-again-) describes how a shared historical period changes a real-time match. An [independent analysis of the campaign](https://riseofnations-dev.neocities.org/re/conquest) also distinguishes computer-versus-computer outcomes from the battles a player actually enters. Use quick strategic outcomes between rivals. Never run eight hidden real-time matches on the browser thread.

## What could spoil a campaign?

| Risk | First comparison | What to look for |
| --- | --- | --- |
| Early capital attacks dominate | Rome invades Gaul at once, then tries the same opening via the Rhine. | If annexation always beats building support, increase the defensive advantage of a capital before increasing its rewards. |
| Every battle starts the same | Play a neutral settlement, a frontier defense and a capital invasion in one age. | The player should have a different first priority each time, even with the same Library choices. |
| The campaign finishes too early or drags on | Record the turn of the last capital capture, the number of battles played by hand and how long an uncontested move takes. | Turn 22 starts Information. A strong early finish is fine. A long closing stretch with only cleanup remaining is a warning. |
| Defending becomes a chore | Stage two incoming attacks after a hard offensive. | Show the likely loss and explain which forces can help before offering automatic defense. Keep a link to each result on the world map. |
| One campaign corrupts another | Save before invading. Win and save again, then load the first file and lose. | The two files must resume with their own territories, clock and armies, and neither can overwrite a skirmish save. |

## How to build it

### 1. A world that can be tested without the client

Keep province IDs stable through display name changes. Verify land and sea routes in both directions, connectedness, legal homelands, historical access to neutral territory, seeded starts and the age clock. The campaign map and clock live outside the simulation of any one battle. The [position](../sim/src/conquest/position.rs) can preview an attack and apply a victory. It has no authority to decide whether a player has a move left or whether a battle was won. The campaign turn logic must check both before changing the position.

### 2. One complete expedition

Play from the full board, with the first test focused on Rome and the two routes into Gaul. Put a campaign entry beside the solo options. Offer a new game or a saved campaign. Reuse the existing rulers, match settings and local simulation for a real encounter. Preserve the player's last skirmish configuration. Keep a single pending battle with a stable campaign ID, battle ID, attempt, seed, rulers, age limits, terrain and stakes. Save it before leaving the strategic map.

Exercise attack, defense, surrender and a normal quit. Use the local player's actual result. Apply the outcome once and return through the existing session cleanup. A replay, tutorial, ordinary skirmish or stale checkpoint can never take land. Save before advancing a turn. The first end-to-end review must include exiting and restarting the game during a battle and again after a win.

### 3. A complete round

Each active empire gets an opportunity to move and attack. A promised defensive battle suspends the round until addressed. Its preview must survive a reload unchanged. Use the same strength calculation for the forecast and automatic result. Save the outcome before presentation to prevent reopening a decision from silently changing the odds. Record changes in a short turn history. Test capital capture, a lost army, a blocked advance and the final victory while neutral land remains.

### 4. Reasons to choose a route

Introduce a few territory rewards with visible effects. A port might supply an escort, a pass might support a second army and a rich province might finance a frontier fort. Test whether an expedition is worth delaying a capital assault. Vary battle objectives so an unguarded shore, a defended valley and a last stand at a capital feel different. Revisit diplomacy and one-use powers after this works.

### 5. Save and ship

Use versioned, named campaign saves separate from both named skirmish saves and Quick Save. Each should contain compact strategic state plus at most its current full battle checkpoint. Store the board revision, initial capital IDs, owners, active armies, bonuses, treasury, completed rounds, pending actions and encounter identity. Loading an earlier manual save restores the world and any battle together. A result from a later timeline cannot overwrite this one. On native, replace the file atomically. In the browser, report quota failure and preserve the last good save. If a changed map generator makes a battle checkpoint unreadable, preserve the strategic position and offer a restart from its recorded setup.

Before release, test the loop on desktop and WebAssembly, every empire in both opening modes, resume between turns, resume mid-battle, interrupted writes, all age boundaries, automatic defenses and a whole campaign. Keep campaign state out of the multiplayer protocol. Use the same tactical age controls as custom matches once those land.

## Decisions for playtests

- What makes the short objectives worth playing? Test one establishment mission and one short defense before designing more.
- How quickly can a player gain a second army? Should an adjacent force arrive partway through battle, or deploy at the start? What advantage makes an overrun safe?
- What can the treasury buy? Compare a fortification and a second army before adding any more currencies or purchase screens.
- How should a sea invasion feel different from moving over land? Test making the approach determine the battlefield before adding a separate fleet to the world map.
- How should the map show several rival moves without forcing the player to watch every one?
