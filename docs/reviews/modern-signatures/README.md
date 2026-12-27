# Modern signature units

Each empire keeps its [earlier signature](../signature-units/). Research the last upgrade of the line below to see its Modern unit. The pictures use the game's packed sheets, the owners' team colours and the real tier lookup. Each two-second clip stages one exchange at close quarters for the camera. The back rank on land holds its pose for comparison.

## Foot soldiers

From left to right, **Rome's Bersagliere** fires more often but has less health. **Greece's Evzone** hits harder and costs more food. **France's Legion Gunner** has more health but waits longer between bursts.

![Three Modern infantry in two ranks](modern.png)

[Watch the advance and first volley](modern.webp)

## Tanks and artillery

From left to right, **Britain's Churchill** trades reload speed for armour and **Russia's T-34** trades health for a lower food cost. **China's Type 63** hits harder but takes longer to reload. **Korea's K9** trades armour for reach.

![Churchill, T-34, Type 63 and K9](armour.png)

[Watch the tracks, guns and rocket rack in motion](armour.webp)

## Warships

On the left, **Spain's Churruca** trades hull strength for faster fire against surface targets. On the right, **Japan's Yamato** fires a heavier broadside at shorter range.

![Churruca and Yamato under way](navy.png)

[Watch the ships exchange fire](navy.webp)

## Repeat the shots

These scenes run without a window. For the packed sheets, put the debug executable beside the assets directory from a [site build](../../packaging.md). Running from a checkout uses the full-colour originals.

```sh
cargo build -p client
for name in modern armour navy; do
  case "$name" in
    modern) size=1100x530 ;;
    armour) size=1500x600 ;;
    navy) size=1100x480 ;;
  esac
  cargo run -p client -- --dev-capture "signature_$name" "$PWD/target/$name.png" "$size"
  ROE_CAPTURE_SEQUENCE=1 cargo run -p client -- --dev-capture "signature_$name" "$PWD/target/$name.png" "$size"
  img2webp -loop 0 -d 50 -lossy -q 88 -m 4 target/"$name"-??.png -o "target/$name.webp"
done
```
