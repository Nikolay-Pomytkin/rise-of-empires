# Unit review

The roster covers 99 animated looks across four eras. The scholar appears in three cultural portraits. A look is one set of map sheets, so the same unit type can have several looks. The 43 training emblems identify unit tiers across cultures. Each of the 18 signature units uses its own team-coloured portrait for training.

## Inspect every look

From the repository root with Python 3 and Pillow installed, run

```sh
python3 tools/art/roster_review.py target/roster.html --check
```

Open `target/roster.html` in a browser. The file reads sheets from this checkout. The arrow buttons step through the roster. Choose an action, drag the heading slider, switch team colour or pause to advance one frame at a time. The middle figure shows the selected heading. The flanking figures show quarter turns. **Map scale** uses the manifest's density, with a nominal two screen pixels per world pixel on a 1600-pixel-wide canvas. The default enlarges each clip to inspect detail. The viewer approximates team tint and plays the clips in place. Use the game to judge displacement and occlusion.

After a site build, run the same inspection against the indexed PNGs that players get.

```sh
python3 tools/art/roster_review.py target/web-roster.html --assets client/dist/play/assets --check
```

For the original five studies and the motion source see [Medieval people](medieval-people.md).

## Regional uniforms and casualties

Infantry and the archer line have regional uniforms in all four eras. Horsemen, knights, cuirassiers, horse archers and dragoons use regional kit too. The chariot, vehicles, siege engines and most ships use shared designs. The [capture gallery](reviews/graphics-200/) shows the three cultures together.

Each empire has an [earlier signature unit](reviews/signature-units/) and a [Modern Age signature unit](reviews/modern-signatures/). Where they belong to different lines, keep the earlier one in service while researching the other. Compare the same line on two teams, advance the age, then research the next upgrade. Only the upgrade should replace the model. Its training card, selection portrait, team colour and falling pose should agree with the unit on the field.

Each fall has 15 poses in eight directions, with separate base and team layers. Select `fall` in the roster viewer. Compare it with `fall from aim` for kneeling gunners or `fall from work` for citizens. The first seven poses differ, then both versions land on the same beat. The client plays the fall once and holds the last pose on the ground. Falling units lose picking, bars and occlusion overlays immediately. Ships and embarked units sink using their last displayed atlas cell.

Watch how the tank turret and the siege cannon's wheels come to rest. This comparison plays the sprite sheets at half speed.

![Tank and siege cannon wrecks before and after the change](vehicle-wrecks.webp)

## Contact and recovery

Citizens use a mallet in combat. In all eight looks the ninth frame after guard lands on the recorded strike. A worker can hold guard between blows without repeating the swing. The axe and chainsaw stay at the lumber camp.

The second example shows a five-tile shot at quarter speed. The arrow takes about 278 milliseconds to arrive. A soldier used to finish the entire 240-millisecond flinch while the arrow was still in flight. A visible hit now waits for its own projectile. Both examples use the sprite sheets on a scripted timeline.

![Citizen defence and a five-tile arrow before and after the timing changes](guard-and-impact.webp)

## Modern siege crossings

The tank in the middle keeps its ferry. Look for the Type 63’s bank of tubes and the K9’s high barrel on either side. The four guns and the tank cross in 18 poses over 0.8 seconds. The comparison plays the crossing sheets at their normal rates on a scripted course.

![Artillery, Type 63, tank, K9 and Howitzer crossing before and after the change](modern-siege-ferries.webp)

## Check in a match

- Send a citizen into melee in the Middle Ages and again in the Modern Age. Watch for one swing per blow. Interrupt it with a move order.
- Shoot at infantry and a knight across open ground. On a surviving hit, the soldier should brace and the saddle should dip as the shot arrives. A chariot or a tank should stay level. Health still changes on the simulation tick.
- Watch a woodcutter through the short clearing cut. The tree under the axe should give a little at the crown. Look for two leaves starting on different branches.
- Pause a replay with a shot in flight, change speed and resume. Jump back during a fall. The old projectile, impact and falling unit should clear together.

- Watch resting infantry turn their heads and breathe. Compare a mounted unit waiting on land with a ship sitting at anchor. Their idle loops have 12 and 18 poses respectively.
- Order infantry, a knight and a tank to reverse course. All three should turn through intermediate headings. The tank should finish last. Repeat across the boundary between the first and last headings.
- Move a builder away from the saw and an Industrial miner away from the drill. Each should rise in place before stepping out. A worker killed while kneeling should fall directly from that pose.
- Have a tank or field gun destroy its target in one shot. Watch for one recoil, then a return to rest. A new move order should take effect immediately.
- Check both airfields for a single moving windsock. Watch the Modern radar and smelter smoke through a full loop.
- Inspect a horse behind its stable fence, a worker at a market stall and the pigs in a farm pen. Each should move on every match tick, with no jump at the loop boundary.
- On open ground a citizen travels 2.625 tiles per second. The same distance gives the same pose at any speed. Check the transition onto a road, a turn across the heading seam and an order to work midway through a stride.
- Pick a rider and watch a diagonal pair of hooves. When the unit embarks, only the rowing clip should remain. Check that both hands follow the handles when the rower leans back, and the blades lift at rest.
- Send a tank and a K9 across the same inlet. Stop halfway, turn and land. Check that the guns stay on deck until they reach the shore. Earlier siege engines still share the cargo ship.
- Select two teams with similar dark clothing. Inspect the portrait, occlusion silhouette, selection ring and moving layers as the units pass behind a building. Repeat with the same unit type after an upgrade.
- Compare a fishing boat at its site with a boat under way. The crests should stay at the waterline as the hull moves. Turn the Industrial boat through all eight headings and check that its floats stay connected to the net.
- Watch an Armoured Car reverse while firing. Both flashes should be visible before its wheels resume turning. The Churruca and Yamato fire their forward guns in the same sequence.
- On a crowded shore, verify that the front rank stops and the following units settle behind it. A road or leader bonus still multiplies the base speed.

## Scope

Land travel uses one clip per look. Citizens jog, the laden merchant walks, horses trot and vehicles roll. Walking and sailing use 16 headings. Work, rowing, idle and attacks use eight. The atlas limit remains 2048 pixels per side. The packer can lower the density of a movement clip independently of the others. The largest models therefore lose some fine detail when magnified.

The movement values in `assets/data/units.roe` apply to new units and to existing units when a save is restored. A fixed trip now takes one third longer in the absence of other changes. Caravans earn the same gold per delivery and make fewer deliveries. Previous command recordings can diverge under the new rules. Multiplayer follows the simulation built into the match server.
