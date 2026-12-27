# Library projects

The age rule still accepts three of four tracks. Research any skipped levels later. When the Information Age and all 32 levels are complete, the Library offers these four projects in any order. Upgrades at other buildings are optional.

| Project | What changes |
| --- | --- |
| Strategic Shield | Buildings take 75% less damage from enemy bombs and nuclear strikes. Protection is checked at impact. Exposed units, friendly fire and the shared launch count are unaffected. |
| World Federation | Ordinary captured buildings settle immediately, even during assimilation. Town centers and wonders keep their countdowns. |
| Global Prosperity | Workers, scholars, fishing boats and camped merchants produce 25% more after other bonuses. Storage caps remain. |
| Automation | Training takes half as long, including the time left on current orders. Research speed stays the same. |

## A fully researched Library

These staged scenes use the command card and expanded view from a native build. Each shows the moment all four projects become available. See the [simulation tests](../../../sim/src/tests/projects.rs) for the effects in a match.

![Four projects on the Library card](projects.png)

![All 32 levels and the four projects](projects_tree.png)

[Compact card](compact.png) · [Compact expanded view](compact_tree.png)

## Repeat the shots

```sh
for scene in projects projects_tree; do
  for size in 1500x850 1120x680; do
    cargo run -p client -- --dev-capture "library_$scene" "$PWD/target/$scene-$size.png" "$size"
  done
done
```
