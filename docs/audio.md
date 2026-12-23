# Sound and music

[Listen to the one-minute stereo preview](audio-preview.mp3). The preview sends a timed sequence of events through the desktop mixer at the default settings. It compresses four eras into one minute so you can hear the transitions. The recording has an overall gain boost and a short fade at the end.

| Time | Listen for |
| --- | --- |
| 0:00 | A flute and plucked strings. A selection, an order, footsteps crossing the screen and hammering on the left. |
| 0:10 | An age advance, a medieval market on the left, a forge on the right, hooves and the research chime. |
| 0:22 | The industrial theme and a harbor. |
| 0:30 | The two-note attack warning, drums, bows, gunfire, cannon fire and a building falling. |
| 0:49 | The battle piece recedes into the modern theme. |

## Playing a match

**Settings → Audio** is available from the main menu and pause screen. Master starts at 72%, Music at 50%, Effects at 80% and Ambience at 55%. Effects includes orders and alerts. Ambience covers construction, markets, smelters and dockyards. Mute preserves all four levels. The browser needs a click, tap or key press before it can play audio.

Use the play button beside a slider to hear that channel at the current volume. Music plays the start of Hearth, Effects plays the research chime, and Ambience plays the market. Master combines all three. While a sample plays, you can adjust the levels. Press the same button again to stop, or leave Audio. The normal soundtrack continues in the background and becomes audible again when the preview ends.

Zoom in on a busy town and pan across it. A sound takes its position from the camera when it starts. The mix falls away at the edges of the view and as you zoom out. A group of units making the same sound in a frame contributes only its loudest member. The mixer leaves four extra slots for feedback and notifications. If a volley and several alerts overlap at high volume, the effects briefly turn down together to reduce distortion.

Launches and impacts check visibility separately. You can hear a projectile land in view without hearing the shooter in the fog. The attack warning follows the existing alert for the player being viewed, even when the attack is off screen.

## The score

[Hear 82 seconds of the newer pieces](music-preview.mp3), about 12 seconds of each: Terrace, Pilgrim (0:11), Gaslight (0:23), Skyline (0:34), Barrage (0:46), Laurel (0:57) and Embers (1:08).

Each era has two pieces that take turns, with 20 to 50 seconds of quiet between them. The menu and the first era open with Hearth. When an era changes, its first piece fades in over 2.4 seconds once ready.

| Era | First | Then |
| --- | --- | --- |
| Ancient, Classical | [Hearth](../client/assets/audio/hearth.mp3) | [Terrace](../client/assets/audio/terrace.mp3): a pipe, a low reed and a lyre over a frame drum. G Mixolydian, 6/8. |
| Medieval, Gunpowder | [Cloister](../client/assets/audio/cloister.mp3) | [Pilgrim](../client/assets/audio/pilgrim.mp3): a road song for fiddles, a recorder and a lute over a drone. E Dorian, in three. |
| Enlightenment, Industrial | [Foundry](../client/assets/audio/foundry.mp3) | [Gaslight](../client/assets/audio/gaslight.mp3): a waltz for a clarinet, a cello and violins over plucked strings. B flat major. |
| Modern, Information | [Meridian](../client/assets/audio/meridian.mp3) | [Skyline](../client/assets/audio/skyline.mp3): a cello and violins over a marimba. A major, five beats to the bar. |

Visible fighting or the attack warning brings in a battle piece over 1.8 seconds: [Standards](../client/assets/audio/standards.mp3) in the first two eras, and [Barrage](../client/assets/audio/barrage.mp3) (low brass, snare drums and steel, in E minor) in the ages of guns. The era piece keeps playing underneath with its volume lowered to silence. After 12 seconds without combat cues the music returns over four seconds. A battle that outlasts an age keeps the piece it began with.

When a match is won or lost, the music stops, and three seconds later [Laurel](../client/assets/audio/laurel.mp3) or [Embers](../client/assets/audio/embers.mp3) plays once. Closing the end screen to play on brings the era's music back.

The first five pieces share melodic phrases in D minor. The seven newer ones share nothing with them or with each other. They run for 12 minutes 20 seconds and add 7.52 MiB. [pieces.py](../tools/audio/pieces.py) holds their notes. Its players take a whole phrase at a time: slurred notes slide into one another, vibrato starts late and grows, the tone brightens as it gets louder, and wood, brass and a hall color the sound.

```sh
target/audio-env/bin/python tools/audio/pieces.py --check
target/audio-env/bin/python tools/audio/pieces.py
```

The first command renders nothing. It checks every tune against its chords for reach, leaps, clashes on strong beats and phrases that end nowhere, and checks tunes that sound together for clashes and parallel fifths. The second renders the pieces and sets every player to a measured loudness. `python3 tools/audio/measure.py <file>` reports loudness, peaks, and clicks at the start or end of any sound.

## Assets and verification

The five stereo pieces run for about 10 minutes 28 seconds. Together with 19 mono cues, they occupy about 6.84 MiB. Bevy loads the current theme, requests effects when the match art is ready and fetches battle music on demand. None of these requests blocks play. Desktop streams the score through Rodio. The browser decodes the same MP3s using Web Audio and releases old themes after a transition. Switching tabs suspends playback and drops transient sounds.

The scores, instruments and effects in [tools/audio](../tools/audio) use seeded synthesis. The game ships the rendered MP3s. Regeneration is optional and overwrites files in `client/assets/audio`. From the repository root, with Python 3.9 and the versions used for this render, run

```sh
python3 -m venv target/audio-env
target/audio-env/bin/pip install numpy==2.0.2 scipy==1.13.1 soundfile==0.13.1
target/audio-env/bin/python tools/audio/score.py
target/audio-env/bin/python tools/audio/effects.py
```

Run the desktop tests with `cargo test --locked -p client`. They include offline stereo playback, loading, mute, alert priority, camera position, fog, and score transitions. Run `node --test scripts/test-web-audio.mjs` for the browser adapter with a simulated audio context. For a listening check on the web, start a skirmish, switch tabs during a volley and return. Music should resume without a burst of old effects.
