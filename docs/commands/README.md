# Selection and command feedback

Select a group, give it a destination, then hold **Alt** (**Option** on Mac). The guides disappear when you let go. The other cues appear while you aim, drag or issue an order.

## Read a split order

The blue soldiers have two tasks. Follow the gold dashes to the shared destination in the field and the red dashes to the rider under attack. Each group draws one line from its centre, so a large formation gets one marker. The red ring sits on the ground under the rider and disappears if the rider leaves sight.

![Two groups with a gold destination diamond and a red target ring](orders.webp)

For moves, formations and minimap orders, the gold diamond marks the point you clicked. Units can detour or spread out on arrival. Combat targets, work assignments, fishing, trading and merchant trips come from the current match snapshot. Patrols and rally points keep their existing flags.

## Preview the selection

The box encloses six soldiers and two citizens. The faint rings show that the soldiers will be selected. Release to see the rings brighten. Try dragging over equal numbers of soldiers and civilians. The army wins ties. Hold **Shift** to keep the previous selection and add the highlighted group.

![Drag preview followed by the selection after release](selection.webp)

## Check an attack in a crowd

Right-click the rider beside the foot soldier. Four corners close around the rider, then fade over half a second. This cue follows a visible target and confirms the click. Holding **Alt** afterward shows who the troops are actually fighting.

![Red brackets close around the enemy rider and fade](attack.webp)

## Check the pointer

The game draws these 32 × 32 pointers at startup. The first eleven panels enlarge each emblem. Open the sheet at full resolution to see the 1× set in the lower right. The placement hammer retains its striking point and the small emblems leave the arrow tip in place.

![Sheet of the eleven order pointers](cursors.png)

| Select | Hover over | Look for |
| --- | --- | --- |
| Citizen | Farm, mine, lumber camp | Wheat, pickaxe, axe |
| Citizen | Damaged building or construction site | Hammer, even when the workplace is full |
| Soldier | Friendly castle, enemy unit, open ground | Shield, crossed swords, plain arrow |
| Fishing boat | Fish | Fish emblem |
| Caravan or merchant | Trade post or revealed rare resource, respectively | Coins |
| Returning scholar | University | Work hand |
| Scout | Enemy unit | Blocked emblem |

## Identify buildings

Hover over a visible building to see its type above its health bar. A completed workplace shows the name beside its worker count. Move the pointer away from a selected workplace and only the count remains. Construction sites show the type immediately. A city shows its size above the rooftops and keeps its place name below.

![A hovered farm shows its building type and both occupied worker slots](building-hover.webp)

## Check a refused or limited order

Right-click a full farm with an unassigned citizen. A short message explains why the citizen stayed put. If only some workers fit, the order still goes through. A full garrison also warns, since a space can open while soldiers walk there. Queued scholars reserve university seats.

![A citizen has attempted to join a full farm](workplace.webp)

Try sending land units without a dockyard into explored water. The warning leaves the move intact so they can approach the shore. No terrain hint appears for unexplored ground. A group that stops well short of its goal can trigger a separate notice after two seconds without movement in simulation time.

## Scope of the review

These are staged native captures of the game renderer with the match held still. The selection loop alternates between hold and release. The attack loop samples the cue every 50 ms and pauses before replaying. The pointer sheet uses the actual cursor pixels.

The client remembers clicked goals for movement and garrison orders. The simulation keeps individual waypoints private. Capacity and travel messages reflect what the client can observe, so they can change before arrival. No server or multiplayer protocol change is required.
