# Missile Silo

These are fixed native review scenes. The command card, markers and warning text are drawn by the game. The scenes stage the clock and the damage for comparison. The [simulation tests](../../../sim/src/tests/missiles.rs) check what happens in a match.

## Ready

Research General Staff at the Library and build one silo per city in the Modern Age. Pay to prepare a missile. It stays ready until launched or the silo changes hands. Only the owner gets a timer. The missile on the model stays visible throughout.

![The silo, selected with one missile ready](ready.png)

## Incoming

Mark explored ground, then confirm on the command card. All players see the warning and the affected area on the map. Move units clear before impact. Friendly fire counts.

![A strike with seven seconds left](warning.png)

## Impact

A finished city survives the strike. Ordinary buildings can fall and units in the open can die. The shared counter counts launches, even if the attacker loses the silo before impact.

![The explosion over the town](impact.png)

## Last launch

The last launch needs a separate decision to end the match. A simultaneous launch cannot silently turn an ordinary order into the final one. Only players still in the match when the missile lands draw. Earlier defeats, resignations and departures stand. The captured countdown predates this wording change.

![The final countdown](last.png)

## Repeat the shots

```sh
for name in ready warning impact last; do
  cargo run -p client -- --dev-capture "silo_$name" "$PWD/target/$name.png" 1500x850
done
```
