# Sound and music

[Hear all nine empires in 36 seconds](companies.mp3). This is a staged sampler through the desktop mixer. The Last Ferry plays underneath. From 0:02, a unit answers every three seconds, in order from the British, Chinese, French, Greeks, Japanese, Koreans, Romans, Russians and Spanish. Bows and spears join at 0:21, followed by the ranks behind them. In a match you hear only your own empire's replies.

[Listen to 66 seconds of a match](audio-preview.mp3). Computers play it, and it runs through the desktop mixer at the default settings. Nobody clicks, so no orders are heard. The recording is turned up, with half a second across each join.

| Time | Listen for |
| --- | --- |
| 0:00 | A town by a river in the first era: scythes, an axe and a bird. |
| 0:14 | Night in the third era: crickets, an owl, a pick, an axe, a horse and a sawmill. |
| 0:29 | Slings, swords and bows, a technology found, and the attack warning. |
| 0:46 | Tanks, machine guns and muskets, engines, the attack warning and a building falling. |

## Playing a match

**Settings → Audio** is available from the main menu and pause screen. Master starts at 72%, Music at 50%, Effects at 80% and Ambience at 55%. Effects includes news, orders, unit voices, weapons and troops on the move. Ambience covers work, nature and the distant sounds of battle. Mute preserves all four levels. The browser needs a click, tap or key press before it can play audio.

Use the play button beside a slider to hear that channel at the current volume. Music plays the start of Hearth, Effects plays the research chime, and Ambience plays the market. Master combines all three. While a sample plays, you can adjust the levels. Press the same button again to stop, or leave Audio. The normal soundtrack continues in the background and becomes audible again when the preview ends.

Zoom in on a busy town and pan across it. A sound takes its position from the camera when it starts. The mix falls away at the edges of the view and as you zoom out. A group of units making the same sound in a frame contributes only its loudest member.

Launches and impacts check visibility separately. You can hear a projectile land in view without hearing the shooter in the fog. The attack warning follows the existing alert for the player being viewed, even when the attack is off screen.

## What is heard

The mix has seven parts, each with a level of its own in [cues.rs](../client/src/sound/cues.rs) (`Part::level`).

- **News** is heard wherever the camera is. It includes a match won or lost, a city founded, taken or fallen, a wonder begun or finished, a goal, a building or a unit ready, a siren for incoming aircraft and the countdown to a win by land with its last ten seconds. A sound never says more than the notice it comes with. Important news waits up to five seconds for its turn. The music and other sounds step back only when the announcement starts. Minor news is dropped while another announcement plays. Each air raid notice can sound one siren, even during a less urgent announcement. A siren that cannot start within half a second is skipped.
- **The player's hand** covers selecting, ordering, trading and refused clicks. [Attack and attack-move](../client/assets/audio/attack_order.mp3) have their own acknowledgement, including orders queued with Shift. A group gets one response. Select one of your units, send it somewhere, assign work or order an attack to hear its voice. Each empire has six short English lines, with two takes each for travel and battle. Repeating a click still gives the usual sound while the unit is quiet. A selection leaves 1.5 seconds before another line, an order 2.5. The same kind of response waits longer. Units leave room for announcements. Buildings, refused orders, other players and replays get no spoken reply.
- **Battle** changes from spears and slings to steel and bows, then muskets and big guns. Related weapons share a cooldown to keep a mixed army from overwhelming the field. A catapult or trebuchet stone landing on dry ground makes one of two cracks ([first](../client/assets/audio/stone_hit.mp3), [second](../client/assets/audio/stone_hit_2.mp3)). A shell still explodes. Both splash in water. Two visible volleys or blows at least half a second and less than 2.5 seconds apart bring in [distant ranks](../client/assets/audio/ranks.mp3). The strongest source in view sets their level. They fade after 2.5 seconds without another exchange. An off-screen warning, a falling building or a projectile landing cannot start them.
- **Aircraft**: Biplanes or jets going over, bombs falling and landing, anti-air guns and their shells, and the end of a squadron. A squadron is heard coming and is loudest as it passes; one that circles is quieter. All this has eight voices of its own, so a raid takes none from the battle, the troops or the work below it.
- **On the move**: feet, hooves, wheels, engines, oars and steamers.
- **Work**: axes, picks, scythes, pigs, hammers, mills, markets, forges, factories, oil pumps, nets, engines ticking over on an airfield with squadrons at home, and caravans being paid. An axe, pick or hammer asks for a sound as the tool lands. The short second axe cut is already in the double recording. Whatever the size of the town, one is heard at a time, a few seconds apart, and the one not heard for longest goes first.
- **Nature**: leaves, wind, rivers, the sea and crickets at night, as much of each as there is in view, and now and then a bird, a dove, a gull or an owl. Land the player has not explored is silent.

The effects heard most have two to four takes, and none plays twice in a row.

How often a sound begins in a 40-minute match between computers. The eras are heard from the usual height, the last two columns through the whole match. Everyone is carried on to the next era after 10, 20 and 30 minutes, so that one match has all four.

| A minute | Era 1 | Era 2 | Era 3 | Era 4 | Zoomed in | Zoomed out |
| --- | --- | --- | --- | --- | --- | --- |
| News | 2.6 | 5.4 | 6.3 | 5.0 | 4.7 | 4.7 |
| Weapons | 40 | 63 | 30 | 108 | 61 | 77 |
| On the move | 36 | 48 | 73 | 87 | 42 | 98 |
| Work | 13 | 10 | 14 | 12 | 9.9 | 13 |
| Birds, doves, gulls and owls | 2.0 | 1.3 | 2.1 | 1.7 | 1.4 | 1.9 |

## The score

[Hear an earlier 82-second sampler](music-preview.mp3) of Terrace, Pilgrim (0:11), Gaslight (0:23), Skyline (0:34), Barrage (0:46), Laurel (0:57) and Embers (1:08).

The menu plays [Hearth](../client/assets/audio/hearth.mp3). An Ancient start keeps it playing until the first playable frame and the new piece is ready. Music fades between eras over 2.4 seconds. Within an era, pieces take turns with 20 to 50 seconds of quiet between them.

| Era | First | Then |
| --- | --- | --- |
| Ancient, Classical | [River Market](../client/assets/audio/river_market.mp3) (2:16), a reed and bowed strings over lyre and drum in 7/8 | [Terrace](../client/assets/audio/terrace.mp3), then [Hearth](../client/assets/audio/hearth.mp3) |
| Medieval, Gunpowder | [Cloister](../client/assets/audio/cloister.mp3) | [The Last Ferry](../client/assets/audio/last_ferry.mp3) (1:36), a wooden flute answered by bowed strings over lute and hand drum, then [Pilgrim](../client/assets/audio/pilgrim.mp3): a road song for fiddles, a recorder and a lute over a drone. E Dorian, in three. |
| Enlightenment, Industrial | [Foundry](../client/assets/audio/foundry.mp3) | [Gaslight](../client/assets/audio/gaslight.mp3): a waltz for a clarinet, a cello and violins over plucked strings. B flat major. |
| Modern, Information | [Meridian](../client/assets/audio/meridian.mp3) | [Skyline](../client/assets/audio/skyline.mp3): a cello and violins over a marimba. A major, five beats to the bar. |

In the first two eras, a warning or visible fighting at least a second apart brings in a 12-second passage over the town music. [Call](../client/assets/audio/skirmish_a.mp3) and [Reply](../client/assets/audio/skirmish_b.mp3) alternate with at least 30 seconds between starts. If the audio takes a second or longer to arrive, that passage is skipped. A lone volley and its impact count only once.

If fighting continues for eight seconds after that first exchange, a fresh strike brings in [Standards](../client/assets/audio/standards.mp3). More than four seconds of quiet resets the buildup. From Enlightenment on, fighting or a warning brings in [Barrage](../client/assets/audio/barrage.mp3) right away. The full battle track fades in over 1.8 seconds while the town piece continues silently. After 12 seconds of calm the town returns over four seconds. A battle that outlasts an age keeps its track.

When a match is won or lost, the music stops, and three seconds later [Laurel](../client/assets/audio/laurel.mp3) or [Embers](../client/assets/audio/embers.mp3) plays once. Closing the end screen to play on brings the era's music back.

The first five pieces in [score.py](../tools/audio/score.py) share melodic phrases in D minor. [pieces.py](../tools/audio/pieces.py) holds the other scripted pieces. Its players take a whole phrase at a time. Slurred notes slide into one another, vibrato starts late and grows, and the tone brightens as it gets louder.

```sh
target/audio-env/bin/python tools/audio/pieces.py --check
target/audio-env/bin/python tools/audio/pieces.py
```

The first command renders nothing. It checks every tune against its chords for reach, leaps, clashes on strong beats and phrases that end nowhere, and checks tunes that sound together for clashes and parallel fifths. The second renders the pieces and sets every player to a measured loudness. `python3 tools/audio/measure.py <file>` reports loudness, peaks, and clicks at the start or end of any sound.

## Assets and verification

The game ships 16 music tracks, 113 mono effects, 54 mono replies, five stereo stretches of nature and one stereo battlefield, about 19.56 MiB in all. The menu preload skips the new files. After the match art is ready, the client requests only the six replies for the local empire (34–56 KiB), and only with Effects on. A missing line is skipped. The battlefield waits for visible fighting and the Ambience slider. The Last Ferry loads on its turn. Bevy loads the current theme, requests effects a few at a time once the match art is ready, and leaves the arms and engines of a later era until someone reaches it. In the first two eras the mixer can preload the short passages and, after four seconds of continued fighting, Standards. On the web, speculative music requests wait for a quiet connection and respect Save-Data. A cue that's needed can still load on demand. None of these requests blocks play. Desktop streams the score and stereo ambience through Rodio. Web Audio releases old themes after a transition. Switching tabs suspends playback and drops transient sounds, including replies, the battlefield and skirmish cues.

The voices, distant ranks and The Last Ferry are original audio generated with Sound. Each unit voice uses a different read-only catalog voice. The MP3s are the shipped masters. The lines were trimmed and levelled individually, and the 19-second battle ambience has three-second fades for overlapping playback. [replies.rs](../client/src/sound/replies.rs) maps orders and empires to the clips.

To rebuild the sampler, run these commands from the repository root. The listening copy has a short fade at both ends and 11 dB of extra gain.

```sh
cargo test --locked -p client record_companies -- --ignored
ffmpeg -i target/match/companies.wav -af "afade=t=in:d=0.12,afade=t=out:st=35:d=1,volume=11dB" -codec:a libmp3lame -q:a 2 docs/companies.mp3
```

The other scores, instruments and effects in [tools/audio](../tools/audio) use seeded synthesis. Regeneration is optional and overwrites their MP3s in `client/assets/audio`. From the repository root, with Python 3.9 and the versions used for this render, run

```sh
python3 -m venv target/audio-env
target/audio-env/bin/pip install numpy==2.0.2 scipy==1.13.1 soundfile==0.13.1
target/audio-env/bin/python tools/audio/score.py
target/audio-env/bin/python tools/audio/effects.py
for part in weapons work nature moments aircraft; do target/audio-env/bin/python tools/audio/$part.py; done
```

Every sound in the last five files is seeded by its own name. Name one to render only that: `tools/audio/work.py chop_2`. [acoustics.py](../tools/audio/acoustics.py) holds what they are made of, from a blow on wood to a bubble. `tools/audio/measure.py <file or folder>` reports loudness, clipping, clicks at the start and end, and a hum or whine in what should be noise. With `--pictures <folder>` it also draws the spectrograms (it needs matplotlib).

Run the desktop tests with `cargo test --locked -p client`. They include offline stereo playback, loading, mute, news and its order, camera position, fog, and score transitions. Run `node --test scripts/test-web-audio.mjs` for the browser adapter with a simulated audio context. For a listening check on the web, start a skirmish, switch tabs during a volley and return. Music should resume without a burst of old effects.

Three more tests play a match of the computers through the real mixer, and only run when asked. The first counts every sound, and with `LOUD=1` plays everything as loud as the sliders go to see how high the mix peaks. The second writes scenes of the match to `target/match`, those of the preview unless `SEED` and `SCENES` name others. The third plays a battle, and the same battle with nine squadrons coming over it between four guns, and says how often each sound is heard and how loud it all is (`FROM`, a second of the match, and `LENGTH` choose another battle):

```sh
cargo test -p client count_a_match -- --ignored --nocapture
cargo test -p client record_a_match -- --ignored --nocapture
cargo test -p client raid_over_a_battle -- --ignored --nocapture
```
