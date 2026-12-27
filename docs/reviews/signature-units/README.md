# Signature units

These are windowless captures from the native game using packed unit sheets. Each column shows one empire. On land the rear rank stays in place while the front rank closes and attacks. These scenes stage a single exchange for comparison. The distances and timing between opponents are for the camera.

## Infantry

From left to right, the **Roman Legionary** fights behind a curved shield, the **Greek Hoplite** thrusts past a round shield, the **Japanese Samurai** cuts with both hands and the **Spanish Tercio Pikeman** lowers a long pike.

![Two ranks of the four signature infantry](blades.png)

[Watch the infantry exchange](blades.webp)

## Ranged troops and cavalry

From left to right, the **English Longbowman** draws and releases, the **Chinese Chu Ko Nu** cycles a repeating crossbow, the **Russian Streltsy** fires a matchlock from an axe rest and the **French Gendarme** couches a lance.

![Two ranks of archers, marksmen and mounted lancers](ranks.png)

[Watch the volley and lance attack](ranks.webp)

## Warships

Two **Korean Turtle Ships** in different team colours. Watch the banks of oars and the shot from the dragon prow.

![Two Turtle Ships, one blue and one red](fleet.png)

[Watch the ships fire](fleet.webp)

## Repeat the shots

Run from the repository root. A checkout draws full-colour sheets by default. For the packaged version, make a [site build](../../packaging.md) first and place the debug executable beside the resulting `client/dist/play/assets` folder in a temporary directory. Run that copy with the same capture arguments.

```sh
cargo build -p client
for name in blades ranks fleet; do
  size=1350x560
  if [ "$name" = fleet ]; then size=1024x420; fi
  cargo run -p client -- --dev-capture "signature_$name" "$PWD/target/$name.png" "$size"
  ROE_CAPTURE_SEQUENCE=1 cargo run -p client -- --dev-capture "signature_$name" "$PWD/target/$name.png" "$size"
  img2webp -loop 0 -d 50 -lossy -q 88 -m 4 target/"$name"-??.png -o "target/$name.webp"
done
```

The player snapshots select the real empire and research tier. The 40-frame sequences sample one game tick every 50 ms and restart after two seconds.
