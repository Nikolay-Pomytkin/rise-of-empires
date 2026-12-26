"""Render the newer pieces of music.

python3 tools/audio/pieces.py [name ...]     render them (all of them if none is named)
python3 tools/audio/pieces.py --check        mark every tune by rule, and render nothing

`score.py` holds the first five pieces: one key, one bar length, shared phrases.
These differ in key, metre, pace and players, and share nothing.
"""

import sys

import numpy as np
import players
from players import (
    CELLO, VIOLA, VIOLIN, bass_drum, bells, bowed, brush, celesta, clarinet, cymbal, felt, frame_edge, frame_low,
    horns, jingle, lute, lyre, marimba, pad, pipe, pizzicato, reed, section, shaker, snare, tabor, timpani, vibes,
    voices,
)
from stage import Stage, chord_at, faults, harmony, quarrels

# Every tune, in the units its piece counts in, with its harmony below it and how
# far down and up its player reaches.
TUNES = {}


def tune(name, bar, strong, reach, *lines):
    """Lines come in pairs: notes, then chords."""
    TUNES[name] = (bar, strong, reach, " | ".join(lines[::2]), " ".join(lines[1::2]))
    return TUNES[name][3], TUNES[name][4]


def lay_out(chords, count, low, high, before=None):
    """The chords as voices that move as little as possible."""
    laid = []
    for some in harmony(chords):
        for chord in some:
            before = chord.lay(count, low, high, before)
            laid.append((chord, before, 1 / len(some)))
    return laid


def hold(part, stage, chords, bar, count, low, high, level=0.6, wood=VIOLA, each=3, spread=0.5, **how):
    """Strings holding the harmony, a line to a voice; a note that stays is not
    bowed again."""
    laid = lay_out(chords, count, low, high)
    for voice in range(count):
        line, at = [], 0.0
        for _, notes, share in laid:
            length = share * stage.bar
            if line and line[-1][2] == notes[voice] and line[-1][1] < 4 * stage.bar:
                line[-1][1] += length
            else:
                line.append([at, length, notes[voice], 0.6])
            at += length
        centre = spread * (2 * voice / max(1, count - 1) - 1)
        part.sing(section, line, bar, level, wood=wood, players=each, width=0.35, centre=centre, **how)


def figure(part, stage, kit, chords, bar, steps, count=3, low=50, high=65, floor=40, level=0.5, spread=0.16, more=None):
    """An accompaniment: for each bar, (unit, which note, how loud), where the
    note is the bass "b", its fifth "5", or one of the chord counted from below.
    `more` replaces the steps in every fourth bar."""
    at = bar * stage.bar
    laid = lay_out(chords, count, low, high)
    for i, (chord, notes, share) in enumerate(laid):
        length = share * stage.bar
        for unit, which, loud in more if more and i % 4 == 3 else steps:
            if unit >= length:
                continue
            if which in ("b", "5"):
                note, pan = (chord.low(floor) if which == "b" else chord.fifth(floor + 3)), part.pan - spread
            else:
                note, pan = notes[which % count], part.pan + spread * (which - 1)
            part.hit(kit, at + unit, note, level=level * loud, pan=float(np.clip(pan, -0.8, 0.8)))
        at += length


def beat(part, bar, bars, stage, steps, level=1.0, fill=None):
    """Drums: (unit, kit, its key if any, how loud, where), bar after bar, with
    `fill` instead in every fourth."""
    for i in range(bars):
        for unit, kit, key, loud, pan in fill if fill and i % 4 == 3 else steps:
            part.hit(kit, (bar + i) * stage.bar + unit, *key, level=loud * level, pan=pan)


def roots(part, stage, chords, bar, floor, level=0.6, player=bowed, **how):
    """The bass: the lowest note of each chord, held."""
    line, at = [], 0.0
    for some in harmony(chords):
        for chord in some:
            length = stage.bar / len(some)
            pitch = chord.low(floor)
            if line and line[-1][2] == pitch and line[-1][1] < 3 * stage.bar:
                line[-1][1] += length
            else:
                line.append([at, length, pitch, 0.65])
            at += length
    part.sing(player, line, bar, level, **how)


# ---- terrace: first light over the fields, a pipe and a lyre in 6/8 ---------

T = (6, (0, 3))
PIPE, REED = (67, 86), (53, 74)
terrace_a = tune("terrace a", *T, PIPE,
    "D5.3 B4.2 A4.1 | B4.3 G4.3 | A4.2 B4.1 C5.2 B4.1 | A4.6", "G Em7 F Dm",
    "D5.3 E5.2 D5.1 | C5.2 B4.1 G4.3 | A4.3 C5.2 B4.1 | G4.5 r.1", "Em7 C F G")
terrace_a2 = tune("terrace a, turned", *T, PIPE,
    "D5.2* E5.1 D5.2 B4.1 | B4.2 A4.1 G4.3 | A4.2 B4.1 C5.1 D5.1 B4.1 | A4.5 r.1", "G Em7 F Dm",
    "D5.2 E5.1 G5.2* E5.1 | D5.1 C5.1 B4.1 G4.3 | A4.2 B4.1 C5.2 B4.1 | G4.5 r.1", "Em7 C F G")
terrace_b = tune("terrace b", *T, PIPE,
    "E5.3 G5.2 E5.1 | D5.3 B4.3 | C5.2 D5.1 E5.2 D5.1 | B4.5 r.1", "C G Am Em",
    "E5.2 F5.1 E5.2 D5.1 | C5.3 A4.3 | A4.2 C5.1 D5.2 C5.1 | B4.5 r.1", "C F Dm7 G")
terrace_b2 = tune("terrace b, closing", *T, PIPE,
    "E5.3 G5.2* E5.1 | D5.3 B4.3 | C5.2 D5.1 E5.2 D5.1 | B4.5 r.1", "C G Am Em",
    "E5.2 F5.1 E5.2 D5.1 | C5.3 A4.3 | A4.2 C5.1 D5.2 A4.1 | G4.6", "C F Dm7 G")
terrace_under = tune("terrace b, the reed below", *T, (60, 79),
    "C5.3 E5.2 C5.1 | B4.3 G4.3 | A4.2 B4.1 C5.2 B4.1 | G4.5 r.1", "C G Am Em",
    "C5.2 D5.1 C5.2 B4.1 | A4.3 F4.3 | F4.2 A4.1 A4.2 F4.1 | D4.6", "C F Dm7 G")
terrace_over = tune("terrace a, a line above", *T, PIPE,
    "r.3 G5.3 | E5.4 D5.2 | C5.3 F5.3 | D5.4 r.2", "G Em7 F Dm",
    "r.3 B4.3 | C5.3 E5.3 | F5.3 E5.2 D5.1 | D5.6", "Em7 C F G")
terrace_c = tune("terrace c", *T, REED,
    "A3.4 B3.2 | C4.6 | B3.4 A3.1 G3.1 | A3.5 r.1", "Am F G Am",
    "C4.4 D4.2 | E4.6 | D4.3 C4.2 B3.1 | C4.5 r.1", "Am C Dm7 F",
    "E4.4 D4.1 C4.1 | D4.4 C4.1 B3.1 | C4.3 A3.2 G3.1 | A3.6", "C G F Dm")


def terrace():
    s = Stage("terrace", 6, 3, 60 / 58 / 3, 66, strong=(0, 3))
    ly = s.part("lyre", -5.5, -0.32, 0.3)
    fl = s.part("pipe", 0, 0.12, 0.42)
    rd = s.part("reed", -0.5, 0.3, 0.45)
    lo = s.part("low", -8, 0, 0.35)
    st = s.part("strings", -9, 0, 0.5)
    dr = s.part("drums", -8, -0.1, 0.35)

    def pluck(chords, bar, shape, level=0.5):
        shapes = {
            "sparse": [(0, "b"), (2, 1), (3, 2)],
            "flow": [(0, "b"), (1, 0), (2, 1), (3, 2), (4, 1), (5, 0)],
            "turn": [(0, "b"), (0, 2), (2, 1), (3, 0), (4, 1), (5, 2)],
            "drone": [(0, "b"), (1.5, 0), (3, 1), (4, 2)],
        }
        for i, (chord, notes, _) in enumerate(lay_out(chords, 3, 50, 65)):
            steps = shapes[shape]
            if i % 4 == 3 and shape != "sparse":
                steps = shapes["turn" if shape == "flow" else "flow"]
            for unit, which in steps:
                note = chord.low(40) if which == "b" else notes[which]
                accent = {0: 0.16, 3: 0.09}.get(unit, 0)
                ly.hit(lyre, (bar + i) * 6 + unit, note, level=level + accent, pan=-0.45 if which == "b" else 0.16 * which - 0.35)

    def drums(bar, bars, level=0.6, full=True):
        for i in range(bars):
            steps = [(0, frame_low, 0.8), (2, frame_edge, 0.4), (3, frame_low, 0.5), (5, frame_edge, 0.45)]
            if full:
                steps += [(1, frame_edge, 0.2), (4, frame_edge, 0.26)]
            if i % 4 == 3:
                steps = [(0, frame_low, 0.8), (2, frame_edge, 0.35), (3, frame_edge, 0.42), (4, frame_edge, 0.5), (5, frame_edge, 0.58)]
            for unit, drum, loud in steps:
                dr.hit(drum, (bar + i) * 6 + unit, level=loud * level / 0.6, pan=-0.15 if drum is frame_low else 0.12)

    # The lyre alone, over a held fifth.
    pluck("G G F G", 0, "sparse", 0.45)
    lo.sing(bowed, [(0, 24, 43, 0.5)], 0, 0.8, wood=CELLO, bright=1500, attack=1.6, release=0.6)
    lo.sing(bowed, [(6, 18, 50, 0.45)], 0, 0.7, wood=CELLO, bright=1700, attack=1.6, release=0.6)
    # The tune.
    fl.sing(pipe, terrace_a[0], 4, 0.95)
    pluck(terrace_a[1], 4, "drone")
    lo.sing(bowed, [(0, 24, 43, 0.5), (24, 23, 43, 0.5)], 4, 0.75, wood=CELLO, bright=1500, attack=0.7)
    # The drum finds the beat.
    pluck("G F C G", 12, "flow", 0.58)
    ly.sing(lambda notes, **_: _plucked(notes, lyre), "D5.2 B4.1 G4.2 A4.1 | C5.3 A4.3 | G4.1 A4.1 C5.1 E5.2 C5.1 | D5.5 r.1", 12, 1.0)
    drums(12, 4, 0.5, False)
    fl.sing(pipe, terrace_a2[0], 16)
    pluck(terrace_a2[1], 16, "flow")
    drums(16, 8, 0.55)
    roots(lo, s, terrace_a2[1], 16, 40, 0.8, wood=CELLO, bright=1700, attack=0.2)
    # Second tune, strings under it.
    fl.sing(pipe, terrace_b[0], 24, 1.05)
    pluck(terrace_b[1], 24, "turn")
    hold(st, s, terrace_b[1], 24, 3, 52, 67, 0.75)
    roots(lo, s, terrace_b[1], 24, 40, 0.85, wood=CELLO, bright=1700, attack=0.2)
    drums(24, 8, 0.5, False)
    # The reed has the first tune, the pipe sings above it.
    rd.sing(reed, terrace_a[0], 32, 1.0, up=-12)
    fl.sing(pipe, terrace_over[0], 32, 0.68)
    pluck(terrace_a[1], 32, "flow")
    roots(lo, s, terrace_a[1], 32, 40, 0.8, wood=CELLO, bright=1700, attack=0.2)
    drums(32, 8, 0.6)
    # Shade: the drum stops, the reed thinks aloud.
    rd.sing(reed, terrace_c[0], 40, 0.95)
    pluck(terrace_c[1], 40, "sparse", 0.42)
    hold(st, s, terrace_c[1], 40, 3, 48, 64, 0.62)
    roots(lo, s, terrace_c[1], 40, 38, 0.75, wood=CELLO, bright=1300, attack=0.5)
    # Everyone.
    fl.sing(pipe, terrace_b2[0], 52, 1.1)
    rd.sing(reed, terrace_under[0], 52, 0.72)
    pluck(terrace_b2[1], 52, "turn", 0.58)
    hold(st, s, terrace_b2[1], 52, 3, 52, 67, 0.85)
    roots(lo, s, terrace_b2[1], 52, 40, 0.9, wood=CELLO, bright=1900, attack=0.15)
    drums(52, 8, 0.62)
    # And the lyre alone again.
    fl.sing(pipe, "r.6 | D5.3 B4.2 A4.1 | G4.6", 60, 0.7)
    pluck("G F G", 60, "drone", 0.45)
    pluck("G F G", 63, "sparse", 0.38)
    lo.sing(bowed, [(0, 18, 43, 0.5), (18, 18, 43, 0.4)], 60, 0.75, wood=CELLO, bright=1400, attack=0.7, release=1.2)
    return s.finish(2.6, tune=("pipe", "reed"))


def _plucked(notes, kit):
    """A tune on something plucked: every note rings into the next."""
    longest = max(n.at for n in notes) + 4.2
    x = np.zeros(round(longest * players.RATE))
    for n in notes:
        kept = players.layer(n.level)
        players.place(x, n.at, kit(n.pitch, kept), n.level / kept)
    return x


# ---- pilgrim: a road song in three, E Dorian, for a fiddle and a recorder ---

P = (6, (0,))
FIDDLE, LOW_STRINGS = (55, 84), (48, 76)
pilgrim_a = tune("pilgrim a", *P, FIDDLE,
    "E4.2 F#4.1 G4.1 A4.2 | B4.4 A4.2 | G4.2 F#4.2 E4.2 | F#4.5 r.1", "Em Em G D",
    "E4.2 F#4.1 G4.1 A4.2 | B4.4 D5.2 | C#5.1 B4.1 A4.2 F#4.2 | E4.5 r.1", "Em G A Em")
pilgrim_a2 = tune("pilgrim a, turned", *P, FIDDLE,
    "E4.1 D4.1 E4.1 F#4.1 G4.1 A4.1 | B4.3 C#5.1 A4.2 | G4.1 A4.1 F#4.2 E4.2 | F#4.5 r.1", "Em Em G D",
    "E4.1 D4.1 E4.1 F#4.1 G4.1 A4.1 | B4.2* C#5.1 B4.1 D5.2 | C#5.1 B4.1 A4.2 F#4.2 | E4.5 r.1", "Em G A Em")
pilgrim_b = tune("pilgrim b", *P, FIDDLE,
    "B4.3 C#5.1 D5.2 | E5.4 D5.2 | C#5.2 B4.2 A4.2 | B4.5 r.1", "G Em A Bm",
    "B4.3 C#5.1 D5.2 | E5.2 D5.2 B4.2 | A4.1 G4.1 F#4.2 D4.2 | E4.5 r.1", "G Em D Em")
pilgrim_under = tune("pilgrim b, a second fiddle", *P, FIDDLE,
    "G4.3 A4.1 B4.2 | G4.4 B4.2 | A4.2 G4.2 E4.2 | F#4.5 r.1", "G Em A Bm",
    "G4.3 A4.1 B4.2 | G4.2 F#4.2 G4.2 | F#4.1 E4.1 D4.2 A3.2 | B3.5 r.1", "G Em D Em")
pilgrim_c = tune("pilgrim c", *P, LOW_STRINGS,
    "G3.2 B3.2 D4.2 | D4.3 E4.1 D4.2 | C#4.2 A3.2 B3.2 | C#4.5 r.1", "G G A A",
    "D4.2 C#4.2 B3.2 | A3.3 B3.1 C#4.2 | A3.3 G3.1 F#3.2 | E3.5 r.1", "Bm A D Em")
pilgrim_end = tune("pilgrim, the end", *P, FIDDLE,
    "E4.2 F#4.1 G4.1 A4.2 | B4.4 F#4.2 | E4.6 | r.6", "Em Bm Em Em")

# ---- gaslight: a waltz in B flat, for a clarinet over plucked strings -------

W = (6, (0,))
CLARINET = (50, 84)
gaslight_a = tune("gaslight a", *W, CLARINET,
    "D5.4 F5.2 | F5.3 E5.1 F5.2 | D5.4 Bb4.2 | G4.5 r.1", "Bb Bb Gm7 Gm7",
    "C5.4 Eb5.2 | Eb5.3 D5.1 C5.2 | D5.6 | r.2 A4.2 C5.2", "Cm7 F7 Bb F7",
    "D5.4 F5.2 | A5.3 G5.1 F#5.2 | G5.4 D5.2 | Eb5.4 G5.2", "Bb D7 Gm Eb",
    "F5.4 D5.2 | C5.2 D5.2 A4.2 | Bb4.6 | r.6", "Bb/F F7 Bb Bb")
gaslight_under = tune("gaslight a, the clarinet inside", *W, CLARINET,
    "r.2 F4.2 Bb4.2 | D5.4 C5.2 | Bb4.4 A4.2 | Bb4.2 D5.2 Bb4.2", "Bb Bb Gm7 Gm7",
    "G4.4 C5.2 | A4.4 F4.2 | F4.2 Bb4.2 D5.2 | C5.4 A4.2", "Cm7 F7 Bb F7",
    "Bb4.4 D5.2 | C5.4 A4.2 | Bb4.4 G4.2 | Bb4.4 Eb5.2", "Bb D7 Gm Eb",
    "D5.4 Bb4.2 | A4.4 C5.2 | D5.6 | Bb4.5 r.1", "Bb/F F7 Bb Bb")
gaslight_b = tune("gaslight b", *W, (43, 69),
    "G3.3 A3.1 Bb3.2 | D4.4 Bb3.2 | A3.3 Bb3.1 C4.2 | A3.5 r.1", "Gm Gm D7 D7",
    "F#3.3 G3.1 A3.2 | C4.4 A3.2 | Bb3.3 A3.1 G3.2 | G3.4 r.2", "D7 D7 Gm Gm",
    "Eb4.4 D4.2 | C4.3 D4.1 Eb4.2 | D4.4 Bb3.2 | G3.5 r.1", "Cm Cm Gm Gm",
    "Bb3.2 C4.2 Eb4.2 | D4.3 C4.1 A3.2 | G3.6 | r.6", "Eb D7 Gm F7")
gaslight_c = tune("gaslight c", *W, (55, 84),
    "G4.6 | Bb4.4 C5.2 | D5.4 C5.2 | Ab4.5 r.1", "Eb Eb Bb7 Bb7",
    "F4.6 | Ab4.4 Bb4.2 | C5.4 Bb4.2 | G4.5 r.1", "Bb7 Bb7 Eb Eb",
    "G4.6 | Bb4.4 Db5.2 | C5.6 | Eb5.4 C5.2", "Eb Eb7 Ab Ab",
    "Bb4.4 G4.2 | F4.4 D4.2 | Eb4.6 | r.6", "Eb/Bb Bb7 Eb F7")
gaslight_in = tune("gaslight, the celesta before", *W, (69, 96),
    "F5.2 D5.2 Bb4.2 | F5.2 D5.2 Bb4.2 | G5.2 Eb5.2 C5.2 | A4.2 C5.2 F5.2", "Bb Bb Cm7 F7",
    "F5.2 D5.2 Bb4.2 | D5.2 F5.2 Bb5.2 | A5.2 G5.2 Eb5.2 | F5.6", "Bb Bb F7 F7")
gaslight_out = tune("gaslight, the end", *W, CLARINET,
    "D5.4 F5.2 | F5.3 E5.1 F5.2 | G5.4 Eb5.2 | C5.4 A4.2", "Bb Bb Eb F7",
    "Bb4.6 | r.6 | D5.6 | r.6", "Bb Gm7 Bb Bb")

# ---- skyline: five to the bar, A major, marimba and a cello -----------------

F = (10, (0, 6))
skyline_a = tune("skyline a", *F, (45, 72),
    "E4.6 C#4.4 | B3.9 r.1 | A3.6 C#4.4 | E4.9 r.1", "Aadd9 Aadd9 F#m7 F#m7",
    "F#4.6 E4.2 D4.2 | A3.9 r.1 | B3.6 C#4.4 | B3.9 r.1", "Dmaj7 Dmaj7 E6sus E6sus")
skyline_a2 = tune("skyline a, going on", *F, (45, 72),
    "A4.4 G#4.2 E4.4 | F#4.6 E4.4 | C#4.4 E4.2 F#4.4 | A4.9 r.1", "Aadd9 Aadd9 F#m7 F#m7",
    "A4.4 G#4.2 F#4.4 | F#4.6 C#4.4 | B3.4 C#4.2 E4.4 | E4.9 r.1", "Dmaj7 Dmaj7 E6sus E6sus")
skyline_b = tune("skyline b", *F, (57, 88),
    "D5.6 C#5.2 B4.2 | E5.6 B4.4 | F#5.6 C#5.4 | B4.9 r.1", "Bm7 C#m7 Dmaj7 E",
    "D5.4 E5.2 F#5.4 | G#5.6 E5.4 | A5.4 F#5.2 C#5.4 | E5.9 r.1", "Bm7 C#m7 Dmaj7 E6sus")

# ---- barrage: a battle for the ages of guns, E minor, four square beats -----

M = (8, (0, 4))
BRASS = (40, 72)
barrage_a = tune("barrage a", *M, BRASS,
    "E3.3 B3.1 C4.2 B3.2 | A3.3 G3.1 F#3.4 | G3.3 B3.1 E4.2 D4.2 | B3.7 r.1", "Em D Em B",
    "C4.3 B3.1 A3.2 C4.2 | B3.3 A3.1 G3.4 | F#3.3 G3.1 A3.2 F#3.2 | E3.7 r.1", "Am Em B7 Em")
barrage_over = tune("barrage a, high strings above", *M, (62, 88),
    "B4.4 E5.4 | D5.4 A4.4 | B4.4 G4.4 | F#4.4 B4.4", "Em D Em B",
    "E5.4 C5.4 | B4.4 E5.4 | D#5.4 F#5.4 | E5.8", "Am Em B7 Em")
barrage_b = tune("barrage b", *M, (55, 80),
    "G4.1' G4.1' G4.2 D5.4 | Bb4.3 A4.1 G4.4 | Eb5.3 D5.1 C5.4 | D5.7 r.1", "Gm Gm Cm D",
    "G4.1' G4.1' G4.2 D5.4 | F5.3 Eb5.1 D5.4 | C5.3 Bb4.1 A4.4 | B4.7 r.1", "Gm Bb Am B7")
barrage_c = tune("barrage, the climb", *M, (52, 80),
    "F#4.8 | A4.8 | B4.8 | D#5.8", "B7 B7 B7 B7")
barrage_end = tune("barrage, the end", *M, BRASS,
    "E3.3 B3.1 C4.2 B3.2 | A3.3 G3.1 F#3.4 | E3.3 B3.1 E4.4 | D4.4 C4.4", "Em D Em Am7",
    "B3.4 F#3.4 | G3.4 F#3.4 | E3.8 | r.8", "B7 Em,B7 Em Em")

# ---- laurel: won. embers: lost ----------------------------------------------

laurel_tune = tune("laurel", 8, (0, 4), (57, 86),
    "D4.1 D4.1 A4.4 F#4.1 A4.1 | B4.3 A4.1 G4.2 B4.2 | A4.3 G4.1 F#4.2 E4.2 | F#4.6 r.2", "D G D Bm",
    "A4.1 A4.1 D5.4 A4.1 D5.1 | E5.3 D5.1 B4.2 G4.2 | A4.3 B4.1 A4.2 C#5.2 | D5.8", "D Em A D")
embers_tune = tune("embers", 8, (0, 4), (45, 72),
    "F4.3 E4.1 D4.2 A3.2 | Bb3.3 A3.1 G3.4 | A3.3 G3.1 F3.2 D3.2 | E3.6 r.2", "Dm Gm Dm A7sus",
    "F3.2 G3.2 A3.4 | Bb3.3 A3.1 G3.4 | D3.8", "Bb Gm D5")



def pilgrim():
    s = Stage("pilgrim", 6, 2, 60 / 102 / 2, 72)
    fd = s.part("fiddle", 0, 0.18, 0.36)
    rc = s.part("recorder", -1.5, -0.15, 0.42)
    vl = s.part("second", -4, -0.3, 0.4)
    lt = s.part("lute", -6.5, -0.3, 0.3)
    dr = s.part("drone", -7, 0.0, 0.4)
    st = s.part("strings", -3, 0.0, 0.5)
    tb = s.part("tabor", -9, 0.1, 0.32)
    folk = dict(wood=VIOLIN, bright=4600, vibrato=(5.8, 18, 0.28), attack=0.05, release=0.1, glide=0.035)

    def drone(bar, bars, level=0.6):
        for note, pan in [(40, -0.2), (47, 0.2), (52, 0.0)]:
            line = [(at * 6, min(8, bars - at) * 6 - 0.2, note, level) for at in range(0, bars, 8)]
            dr.sing(section, line, bar, 1.0, wood=CELLO, players=2, width=0.3, centre=pan, bright=1500, attack=0.8, release=0.7)

    walk = [(0, "b", 1.25), (2, 0, 0.8), (3, 1, 0.9), (4, 2, 1.05), (5, 1, 0.75)]
    dance = [(0, "b", 1.3), (0.12, 1, 0.8), (2, 2, 0.95), (3, 1, 0.7), (4, 2, 1.1), (4.12, 0, 0.7), (5, 1, 0.75)]
    slow = [(0, "b", 1.1), (2, 1, 0.8), (4, 2, 0.85)]
    step = [(0, tabor, (), 0.8, 0.05), (2, tabor, (), 0.34, 0.14), (3, tabor, (), 0.28, 0.14), (4, tabor, (), 0.52, 0.08)]
    turn = [(0, tabor, (), 0.8, 0.05), (2, tabor, (), 0.4, 0.14), (3, tabor, (), 0.42, 0.14), (4, tabor, (), 0.5, 0.08), (4.67, tabor, (), 0.36, 0.14), (5.33, tabor, (), 0.44, 0.1)]
    shine = [(4, jingle, (), 0.5, 0.35)]

    # On the road before sunrise.
    drone(0, 28)
    figure(lt, s, lute, "Em Em D Em", 0, slow, level=0.5)
    fd.sing(bowed, pilgrim_a[0], 4, 0.9, tongue="beat", **folk)
    figure(lt, s, lute, pilgrim_a[1], 4, slow, level=0.46)
    # Someone falls into step.
    fd.sing(bowed, pilgrim_a[0], 12, 0.95, tongue="beat", **folk)
    rc.sing(pipe, pilgrim_a[0], 12, 0.8, up=12, tongue="beat", vibrato=(5, 10, 0.35), scoop=0.08, attack=0.035)
    figure(lt, s, lute, pilgrim_a[1], 12, walk, level=0.52, more=dance)
    beat(tb, 12, 8, s, step, 0.85, turn)
    # The recorder leads.
    rc.sing(pipe, pilgrim_b[0], 20, 0.95, up=12, tongue="beat", vibrato=(5, 10, 0.35), scoop=0.08, attack=0.035)
    figure(lt, s, lute, pilgrim_b[1], 20, walk, level=0.52, more=dance)
    beat(tb, 20, 8, s, step, 0.8, turn)
    # Two fiddles.
    fd.sing(bowed, pilgrim_b[0], 28, 1.0, tongue="beat", **folk)
    vl.sing(bowed, pilgrim_under[0], 28, 0.8, tongue="beat", **{**folk, "wood": VIOLA})
    figure(lt, s, lute, pilgrim_b[1], 28, dance, level=0.55, more=walk)
    beat(tb, 28, 8, s, step, 0.95, turn)
    drone(28, 8)
    # Over the pass: no drum, no drone, the low strings sing.
    st.sing(section, pilgrim_c[0], 36, 0.95, wood=CELLO, players=5, bright=3000)
    figure(lt, s, lute, pilgrim_c[1], 36, walk, level=0.46, more=slow)
    roots(dr, s, pilgrim_c[1], 36, 40, 0.8, wood=CELLO, bright=1500, attack=0.25)
    # Down the far side.
    drone(44, 28)
    rc.sing(pipe, pilgrim_a2[0], 44, 0.9, up=12, tongue="beat", vibrato=(5, 10, 0.35), scoop=0.08, attack=0.035)
    figure(lt, s, lute, pilgrim_a2[1], 44, walk, level=0.52, more=dance)
    beat(tb, 44, 8, s, step, 0.7, turn)
    fd.sing(bowed, pilgrim_b[0], 52, 1.0, tongue="beat", **folk)
    vl.sing(bowed, pilgrim_under[0], 52, 0.8, tongue="beat", **{**folk, "wood": VIOLA})
    rc.sing(pipe, pilgrim_b[0], 52, 0.72, up=12, tongue="beat", vibrato=(5, 10, 0.35), scoop=0.08, attack=0.035)
    figure(lt, s, lute, pilgrim_b[1], 52, dance, level=0.58)
    beat(tb, 52, 8, s, step + shine, 1.0, turn + shine)
    fd.sing(bowed, pilgrim_a[0], 60, 1.05, tongue="beat", **folk)
    rc.sing(pipe, pilgrim_a2[0], 60, 0.75, up=12, tongue="beat", vibrato=(5, 10, 0.35), scoop=0.08, attack=0.035)
    figure(lt, s, lute, pilgrim_a[1], 60, dance, level=0.58)
    beat(tb, 60, 8, s, step + shine, 1.0, turn + shine)
    # The inn door.
    fd.sing(bowed, pilgrim_end[0], 68, 0.8, tongue="beat", **folk)
    figure(lt, s, lute, pilgrim_end[1], 68, slow, level=0.42)
    return s.finish(2.2, tune=("fiddle", "recorder", "strings"))


def gaslight():
    s = Stage("gaslight", 6, 2, 60 / 114 / 2, 96, give=0.06, slow=3, by=1.7)
    cl = s.part("clarinet", 0, 0.15, 0.36)
    vn = s.part("violins", 0, -0.1, 0.45)
    vc = s.part("cello", 0.5, 0.1, 0.42)
    pz = s.part("plucked", -5, 0.0, 0.34)
    ce = s.part("celesta", -4, 0.35, 0.5)
    st = s.part("strings", -7.5, 0.0, 0.5)
    oom = [(0, "b", 1.35), (2, 0, 0.7), (2, 1, 0.7), (2, 2, 0.62), (4, 0, 0.62), (4, 1, 0.62), (4, 2, 0.55)]
    pah = [(0, "5", 1.2), (2, 0, 0.7), (2, 1, 0.7), (2, 2, 0.62), (4, 0, 0.62), (4, 1, 0.62), (4, 2, 0.55)]
    drops = [(0, 2, 0.9), (1, 1, 0.6), (2, 2, 0.7), (3, 3, 0.85), (4, 2, 0.6), (5, 1, 0.55)]

    def waltz(chords, bar, level=0.55):
        names = chords.split()
        for i in range(0, len(names), 2):
            figure(pz, s, pizzicato, names[i], bar + i, oom, 3, 53, 67, 34, level)
            if i + 1 < len(names):
                steps = pah if names[i + 1] == names[i] else oom
                figure(pz, s, pizzicato, names[i + 1], bar + i + 1, steps, 3, 53, 67, 34, level)

    # A musical box winds up.
    ce.sing(lambda notes, **_: _plucked(notes, celesta), gaslight_in[0], 0, 0.85, up=12)
    waltz(gaslight_in[1], 0, 0.42)
    # The tune, on one clarinet.
    cl.sing(clarinet, gaslight_a[0], 8, 0.92, tongue="bar")
    waltz(gaslight_a[1], 8)
    hold(st, s, gaslight_a[1], 8, 3, 53, 67, 0.55)
    # G minor: the cello by itself.
    vc.sing(bowed, gaslight_b[0], 24, 0.95, wood=CELLO, bright=3000, vibrato=(5.3, 27, 0.2))
    waltz(gaslight_b[1], 24, 0.48)
    hold(st, s, gaslight_b[1], 24, 3, 55, 70, 0.5)
    cl.sing(clarinet, "r.6 | r.6 | r.6 | r.2 D5.2 C5.2 | r.6 | r.6 | r.6 | r.2 G4.2 Bb4.2 | C5.6 | r.6 | Bb4.6 | r.6 | G4.6 | F#4.6 | G4.6 | A4.4 r.2", 24, 0.62)
    # The violins take the tune, and the clarinet goes under it.
    vn.sing(section, gaslight_a[0], 40, 0.98, wood=VIOLIN, players=6, bright=4000)
    cl.sing(clarinet, gaslight_under[0], 40, 0.5)
    waltz(gaslight_a[1], 40, 0.6)
    hold(st, s, gaslight_a[1], 40, 3, 50, 65, 0.62)
    # Under the lamps: E flat, hardly moving.
    vn.sing(section, gaslight_c[0], 56, 0.86, wood=VIOLA, players=6, bright=3200)
    figure(ce, s, celesta, gaslight_c[1], 56, drops, 4, 67, 86, 60, 0.5, 0.2)
    waltz(gaslight_c[1], 56, 0.42)
    roots(st, s, gaslight_c[1], 56, 39, 0.75, wood=CELLO, bright=1500, attack=0.3)
    # Everyone round once more.
    vn.sing(section, gaslight_a[0], 72, 1.05, wood=VIOLIN, players=6, bright=4400)
    cl.sing(clarinet, gaslight_under[0], 72, 0.54)
    ce.sing(lambda notes, **_: _plucked(notes, celesta), gaslight_a[0], 72, 0.55, up=12)
    waltz(gaslight_a[1], 72, 0.64)
    hold(st, s, gaslight_a[1], 72, 3, 50, 65, 0.8)
    roots(st, s, gaslight_a[1], 72, 34, 0.8, wood=CELLO, bright=1700, attack=0.12)
    # And home.
    cl.sing(clarinet, gaslight_out[0], 88, 0.72)
    waltz(gaslight_out[1], 88, 0.42)
    ce.sing(lambda notes, **_: _plucked(notes, celesta), "r.6 | r.6 | r.6 | r.6 | F5.2 D5.2 Bb4.2 | F5.2 D5.2 Bb4.2 | Bb5.6 | r.6", 88, 0.6, up=12)
    return s.finish(2.0, tune=("clarinet", "violins", "cello"))


def skyline():
    s = Stage("skyline", 10, 2, 60 / 96 / 2, 44, give=0.0, slow=4, by=1.35)
    ma = s.part("marimba", -5, -0.25, 0.3)
    vc = s.part("cello", 0, 0.12, 0.42)
    vn = s.part("violins", 0, -0.05, 0.5)
    vb = s.part("vibes", -5, 0.35, 0.5)
    pf = s.part("piano", -5, 0.0, 0.4)
    pd = s.part("pad", -8, 0.0, 0.3)
    bs = s.part("bass", -8, 0.0, 0.2)
    dr = s.part("drums", -12, 0.0, 0.2)
    # Three and two, over and over, with another way round every other bar.
    one = [(0, "b", 1.25), (1, 0, 0.8), (2, 1, 0.9), (3, 2, 0.95), (4, 0, 0.75), (5, 3, 1.05), (6, 2, 1.1), (7, 1, 0.8), (8, 0, 0.85), (9, 2, 0.75)]
    two = [(0, "b", 1.25), (1, 1, 0.8), (2, 2, 0.9), (3, 0, 0.8), (4, 1, 0.75), (5, 2, 0.95), (6, 3, 1.15), (7, 1, 0.8), (8, 2, 0.95), (9, 0, 0.7)]
    thin = [(0, "b", 1.2), (2, 1, 0.8), (3, 2, 0.9), (5, 3, 1.0), (6, 2, 1.0), (8, 0, 0.8)]
    a, b = skyline_a[1], skyline_b[1]

    def bars(chords, bar, level, shapes=(one, two)):
        for i, name in enumerate(chords.split()):
            figure(ma, s, marimba, name, bar + i, shapes[i % len(shapes)], 4, 62, 78, 54, level, 0.13)

    def air(chords, bar, level=0.5):
        names = chords.split()
        i, before = 0, None
        while i < len(names):
            n = 2 if i + 1 < len(names) and names[i + 1] == names[i] else 1
            chord = chord_at(harmony(names[i]), 10, 0)
            before = chord.lay(4, 50, 69, before)
            start, end = s.when((bar + i) * 10), s.when((bar + i + n) * 10)
            pd.put(max(0, start - 0.5), pad(before, end - start + 1.6, level))
            i += n

    def low(chords, bar, level=0.7, steps=((0, 5.5), (6, 3.5))):
        line = []
        for i, name in enumerate(chords.split()):
            chord = chord_at(harmony(name), 10, 0)
            for unit, length in steps:
                note = chord.low(33) if unit == 0 or i % 2 == 0 else chord.fifth(33)
                line.append((i * 10 + unit, length, note, 0.7 if unit == 0 else 0.55))
        bs.sing(bowed, line, bar, level, tongue="all", wood=CELLO, bright=900, attack=0.05, release=0.12, breathy=0.01, vibrato=(5, 0, 1))

    def bell(chords, bar, level=0.5):
        for i, name in enumerate(chords.split()):
            notes = chord_at(harmony(name), 10, 0).lay(4, 69, 86)
            for unit, which in [((3, 1), (3, 3), (8, 2)), ((2, 3), (6, 2), (6, 0))][i % 2]:
                vb.hit(vibes, (bar + i) * 10 + unit, notes[which], level=level, pan=0.2 + 0.12 * which)

    pulse = [(u, shaker, (), 0.75 if u in (0, 3, 6, 8) else 0.42, 0.3) for u in range(10)]
    pulse += [(0, bass_drum, (), 0.6, 0.0), (6, bass_drum, (), 0.46, 0.0), (3, brush, (), 0.6, -0.2), (8, brush, (), 0.7, -0.2)]
    # Lights in the windows, one floor after another.
    bars("Aadd9 Aadd9 F#m7 F#m7", 0, 0.5)
    air("Aadd9 Aadd9 F#m7 F#m7", 0, 0.35)
    bars(a, 4, 0.55)
    air(a, 4)
    low(a, 4, 0.6)
    bell(a, 4, 0.42)
    # The cello.
    bars(a, 12, 0.55)
    air(a, 12)
    low(a, 12)
    beat(dr, 12, 8, s, pulse, 0.7)
    vc.sing(bowed, skyline_a[0], 12, 0.95, tongue="all", wood=CELLO, bright=2800, vibrato=(5.2, 26, 0.28), attack=0.12)
    # Up on the roof.
    bars(b, 20, 0.5, (thin, two))
    air(b, 20, 0.6)
    low(b, 20, 0.8)
    beat(dr, 20, 8, s, pulse, 0.8)
    vn.sing(section, skyline_b[0], 20, 0.95, tongue="all", wood=VIOLIN, players=6, bright=3600)
    vc.sing(bowed, [(i * 10, 9.6, chord_at(harmony(n), 10, 0).fifth(45), 0.6) for i, n in enumerate(b.split())], 20, 0.6, tongue="all", wood=CELLO, bright=2200, attack=0.2)
    figure(pf, s, felt, b, 20, [(0, 0, 0.9), (0, 2, 0.9), (6, 1, 0.8), (6, 3, 0.8)], 4, 57, 74, 45, 0.6, 0.1)
    # Both.
    bars(a, 28, 0.55)
    air(a, 28, 0.55)
    low(a, 28, 0.75)
    beat(dr, 28, 8, s, pulse, 0.8)
    vc.sing(bowed, skyline_a2[0], 28, 1.0, tongue="all", wood=CELLO, bright=3000, vibrato=(5.2, 26, 0.28), attack=0.12)
    bell(a, 28, 0.5)
    # Late.
    bars("Aadd9 Aadd9 F#m7 F#m7 Dmaj7 Dmaj7 Aadd9", 36, 0.42, (thin,))
    air("Dmaj7 Dmaj7 Aadd9 Aadd9", 40, 0.45)
    figure(pf, s, felt, "Aadd9 Aadd9 F#m7 F#m7 Dmaj7 Dmaj7 Aadd9 Aadd9", 36, [(0, "b", 1.0), (2, 1, 0.8), (4, 2, 0.8), (6, 3, 0.95)], 4, 57, 74, 38, 0.55, 0.1)
    vc.sing(bowed, "r.10 | r.10 | r.10 | r.10 | F#4.6 E4.2 D4.2 | A3.9 r.1 | E4.6 C#4.4 | A3.8", 36, 0.62, tongue="all", wood=CELLO, bright=2200, vibrato=(5.2, 24, 0.28), attack=0.15)
    return s.finish(2.8, tune=("cello", "violins"))


def spiccato(note, level):
    """A short bounced bow on low strings, three desks at once."""
    x = section([players.Note(0.0, 0.13, note, level)], CELLO, 3, 0.4, bright=2600, attack=0.012, release=0.05, breathy=0.12)
    return x[: round(0.42 * players.RATE)] * players.smooth(players.time(0.42)[::-1], 0.08)[: len(x), None]


def anvil(level):
    """Steel on steel in the works behind the lines."""
    pitch = 1130 * players.rng.uniform(0.985, 1.015)
    t = players.time(0.5)
    x = sum(w * np.sin(2 * np.pi * pitch * r * t) * np.exp(-6.9 * t / f) for r, w, f in [(1, 1, 0.4), (1.47, 0.7, 0.3), (2.76, 0.5, 0.2), (4.1, 0.3, 0.12), (5.4, 0.22, 0.09)])
    n = round(0.01 * players.RATE)
    x[:n] += 0.8 * players.noise(n, 2000, 9000) * np.linspace(1, 0, n)
    return 0.3 * level * x * players.smooth(t, 0.001) * players.smooth(t[::-1], 0.05)


short_strings = players.Kit(spiccato, 3)
anvils = players.Kit(anvil, 4)


def barrage():
    s = Stage("barrage", 8, 2, 60 / 138 / 2, 56, give=0.0, slow=2, by=1.35, tail=4.0)
    br = s.part("brass", 0, 0.1, 0.34)
    hn = s.part("horns", 0, -0.2, 0.38)
    lo = s.part("ostinato", -5.5, 0.0, 0.2)
    vn = s.part("violins", -5.5, 0.0, 0.4)
    sn = s.part("snare", -8, 0.12, 0.24)
    tm = s.part("timpani", -7.5, -0.12, 0.34)
    an = s.part("steel", -10, 0.45, 0.4)
    cy = s.part("cymbals", -16, 0.2, 0.3)

    def drive(chords, bar, level=0.6):
        """Eighths in the low strings: root, root, fifth, root."""
        at = bar * 8
        for i, some in enumerate(harmony(chords)):
            for chord in some:
                length = 8 // len(some)
                root = chord.low(36)
                shape = [0, 0, 7, 0, 0, 12, 7, 0] if i % 2 == 0 else [0, 0, 7, 0, 3, 7, 12, 7]
                for u in range(length):
                    step = shape[u]
                    note = root + step
                    if step == 3:
                        note = root + (chord.tones[1] - chord.root) % 12
                    elif step == 7:
                        note = root + (chord.tones[2] - chord.root) % 12
                    lo.put(s.when(at + u) + abs(players.rng.normal(0, 0.004)), short_strings(note, 0.8 if u % 4 == 0 else 0.6), level * (1.15 if u % 4 == 0 else 0.85))
                at += length

    march = [(0, 0.9), (1, 0.4), (1.5, 0.35), (2, 0.65), (3, 0.38), (3.5, 0.36), (4, 0.85), (5, 0.42), (5.5, 0.36), (6, 0.7), (6.5, 0.32), (7, 0.5), (7.5, 0.45)]
    sparse = [(0, 0.8), (2, 0.5), (3, 0.38), (3.5, 0.4), (4, 0.75), (6, 0.55), (7, 0.42), (7.5, 0.45)]
    roll = [(u / 4, 0.32 + 0.5 * u / 32) for u in range(32)]

    def drums(chords, bar, steps=march, level=0.7, steel=False, fills=True):
        for i, some in enumerate(harmony(chords)):
            for unit, loud in roll if fills and i % 8 == 7 else steps:
                sn.hit(snare, (bar + i) * 8 + unit, level=loud * level, late=0.003)
            root = some[0].low(38) if some[0].low(38) <= 50 else some[0].low(26)
            fifth = some[0].fifth(38)
            for unit, note, loud in [(0, root, 0.95), (3, root, 0.5), (4, fifth, 0.75), (7, fifth, 0.5)]:
                tm.hit(timpani, (bar + i) * 8 + unit, note, level=loud * level, late=0.003)
            tm.hit(bass_drum, (bar + i) * 8, level=0.9 * level, late=0.002)
            if steel:
                for unit in (2, 6):
                    an.hit(anvils, (bar + i) * 8 + unit, level=0.7)

    def crash(bar, level=1.0, up=1.4):
        at = s.when(bar * 8)
        cy.put(max(0, at - up), cymbal(up + 2.6, up, level), 1.0)

    a = barrage_a[1]
    brass = dict(players=3, bright=0.62, flare=1100, width=0.35, attack=0.035, release=0.09)
    calls = dict(players=3, bright=0.68, flare=1700, width=0.4, centre=-0.15, attack=0.03, release=0.09)
    # Drums first, a long way off and then not.
    drums("Em Em Em Em", 0, sparse, 0.5, fills=False)
    drive("Em Em Em B7", 0, 0.45)
    crash(4)
    br.sing(horns, barrage_a[0], 4, 0.92, tongue="all", **brass)
    drive(a, 4)
    drums(a, 4)
    crash(12)
    br.sing(horns, barrage_a[0], 12, 1.0, tongue="all", **brass)
    vn.sing(section, barrage_over[0], 12, 0.85, tongue="all", wood=VIOLIN, players=6, bright=4200, attack=0.06)
    drive(a, 12, 0.65)
    drums(a, 12, march, 0.75, True)
    # Horns call across the valley, a third higher.
    b = barrage_b[1]
    crash(20, 0.8)
    hn.sing(horns, barrage_b[0], 20, 1.0, tongue="all", **calls)
    drive(b, 20, 0.6)
    drums(b, 20, sparse, 0.72)
    hold(vn, s, b, 20, 3, 55, 72, 0.5, VIOLA, 3)
    # The climb: four bars over one chord, the roll growing.
    c = barrage_c[1]
    hn.sing(horns, barrage_c[0], 28, 0.95, tongue="all", **calls)
    drive(c, 28, 0.62)
    drums("B7 B7 B7 B7", 28, sparse, 0.6, fills=False)
    for u in range(64):
        sn.hit(snare, 30 * 8 + u / 4, level=0.22 + 0.5 * (u / 64) ** 1.5, late=0.002)
    # Everything.
    crash(32, 1.15, 2.2)
    br.sing(horns, barrage_a[0], 32, 1.05, tongue="all", **brass)
    hn.sing(horns, barrage_a[0], 32, 0.8, up=12, tongue="all", **calls)
    vn.sing(section, barrage_over[0], 32, 0.95, tongue="all", wood=VIOLIN, players=6, bright=4400, attack=0.06)
    drive(a, 32, 0.7)
    drums(a, 32, march, 0.85, True)
    # A breath: drums and steel only.
    drums("Em Em Em Em", 40, march, 0.62, True, fills=False)
    drive("Em Em C B7", 40, 0.5)
    crash(44)
    br.sing(horns, barrage_a[0], 44, 1.0, tongue="all", **brass)
    vn.sing(section, barrage_over[0], 44, 0.9, tongue="all", wood=VIOLIN, players=6, bright=4200, attack=0.06)
    drive(a, 44, 0.68)
    drums(a, 44, march, 0.8, True)
    crash(52)
    br.sing(horns, barrage_end[0].split("|")[0] + "|" + barrage_end[0].split("|")[1] + "| E3.8 | r.8", 52, 1.0, tongue="all", **brass)
    drive("Em D", 52, 0.62)
    drums("Em D", 52, march, 0.75, fills=False)
    for note in (40, 52):
        tm.hit(timpani, 54 * 8, note, level=0.95)
    tm.hit(bass_drum, 54 * 8, level=0.95)
    lo.sing(section, [(0, 8, 40, 0.8)], 54, 0.42, wood=CELLO, players=5, bright=1800, release=0.5)
    return s.finish(1.9, tune=("brass", "horns"))


def laurel():
    s = Stage("laurel", 8, 2, 60 / 100 / 2, 9, give=0.03, slow=2, by=1.4, tail=4.0)
    hn = s.part("horns", 0, 0.0, 0.42)
    vn = s.part("violins", -2.5, 0.0, 0.45)
    st = s.part("strings", -6, 0.0, 0.45)
    tm = s.part("timpani", -7, -0.1, 0.4)
    bl = s.part("bells", -8, 0.3, 0.5)
    cy = s.part("cymbals", -15, 0.2, 0.3)
    chords = laurel_tune[1]
    first, second = laurel_tune[0].split("|")[:4], laurel_tune[0].split("|")[4:]
    call = dict(players=4, bright=0.62, flare=1600, width=0.5, attack=0.03, release=0.1)
    hn.sing(horns, "|".join(first), 0, 0.92, tongue="all", **call)
    hn.sing(horns, "|".join(second), 4, 1.05, tongue="all", **call)
    hn.sing(horns, [(0, 7, 50, 0.6), (8, 7, 43, 0.6), (16, 8, 50, 0.6), (24, 6, 47, 0.6), (32, 7, 50, 0.7), (40, 8, 52, 0.7), (48, 8, 45, 0.75), (56, 14, 38, 0.8)], 0, 0.6, tongue="all", players=2, bright=0.4, flare=900)
    vn.sing(section, "|".join(second), 4, 1.0, tongue="beat", wood=VIOLIN, players=7, bright=4400)
    hold(st, s, chords + " D", 0, 3, 54, 71, 0.8)
    roots(st, s, chords + " D", 0, 38, 0.9, wood=CELLO, bright=1800, attack=0.1)
    for i, some in enumerate(harmony(chords)):
        root = some[0].low(38)
        for unit, loud in [(0, 0.85), (4, 0.5), (6, 0.42)] if i < 7 else [(0, 0.95)]:
            tm.hit(timpani, i * 8 + unit, root, level=loud)
    for u in range(24):
        tm.hit(timpani, 6 * 8 + 2 + u / 4, 45, level=0.25 + 0.5 * u / 24, late=0.002)
    for bar, up in [(4, 1.2), (7, 1.8)]:
        cy.put(s.when(bar * 8) - up, cymbal(up + 2.6, up))
    for unit, note in [(56, 74), (57, 69), (58, 66), (59, 62), (60, 74), (61, 69), (62, 66), (63, 74), (64, 62)]:
        bl.put(s.when(unit), bells(note, 0.6, 2.6))
    return s.finish(2.6, tune=("horns", "violins"))


def embers():
    s = Stage("embers", 8, 2, 60 / 58 / 2, 7, give=0.05, slow=2, by=1.25, tail=4.5)
    vc = s.part("cello", 0, 0.05, 0.5)
    st = s.part("strings", -7, 0.0, 0.55)
    vo = s.part("voices", -9, 0.0, 0.6)
    tm = s.part("drum", -9, 0.0, 0.45)
    pf = s.part("piano", -7, 0.0, 0.5)
    notes, chords = embers_tune
    vc.sing(bowed, notes, 0, 0.92, wood=CELLO, bright=2600, vibrato=(5.0, 28, 0.25), attack=0.14, release=0.3)
    hold(st, s, " ".join(chords.split()[1:6]), 1, 3, 50, 67, 0.55, attack=0.5, release=0.6)
    st.sing(section, [(0, 8, 50, 0.55)], 6, 0.9, wood=VIOLA, players=3, attack=0.5, release=1.2)
    st.sing(section, [(0, 8, 57, 0.5)], 6, 0.9, wood=VIOLA, players=3, attack=0.7, release=1.2)
    st.sing(section, [(0, 8, 64, 0.45)], 6, 0.8, wood=VIOLA, players=3, attack=1.0, release=1.2)
    vo.sing(voices, [(0, 16, 57, 0.5), (16, 8, 58, 0.55), (24, 8, 57, 0.5)], 2, 0.8)
    figure(pf, s, felt, chords, 0, [(0, "b", 1.0), (4, 1, 0.55)], 3, 53, 69, 38, 0.6)
    for bar, loud in [(0, 0.55), (2, 0.4), (4, 0.45), (6, 0.5)]:
        tm.hit(bass_drum, bar * 8, level=loud)
    return s.finish(3.2, tune=("cello",))


# ---- river market: the boatmen's call, seven eighths in groups of 3, 2, 2 ----

M = (7, (0, 3, 5))
market_call = tune("market call", *M, (60, 81),
    "r.1 A4.2! C5.1 ~D5.1 A4.1 G4.1 | E4.3 r.2 G4.1' C5.1",
    "F6 C/E",
    "D5.2! ~C5.1 A4.2* F4.1 G4.1 | B4.3 ~A4.1 G4.1 r.2",
    "Dm7 G6",
    "r.1 A4.1 C5.1 E5.2! D5.1 C5.1 | G4.2' r.1 E4.1 G4.1 A4.2",
    "Fmaj7 C6",
    "C5.3! ~B4.1 A4.1 G4.1 E4.1 | r.3 D4.1 E4.1 G4.2",
    "Am7 G6",
    "A4.2 ~C5.1! D5.2 ~E5.1 F5.1 | E5.3! ~B4.1 C5.1 D5.1 B4.1",
    "Dm7 Em7",
    "C5.2! ~A4.1 G4.2 A4.1 F4.1 | E4.3 r.2 G4.1 E4.1",
    "Fadd9 C/E",
    "D4.2 G4.1 C5.1 ~B4.1 G4.2 | A4.3 ~G4.1 F4.3",
    "Gsus,G F6")

market_answer = tune("market answer", *M, (48, 67),
    "r.2 D3.1 F3.2 ~A3.2 | G3.3! E3.2 r.2 | A3.2 C4.1 D4.2 C4.2 | B3.4 ~G3.3",
    "Dm7 C/E F6 G",
    "A3.3! G3.1 E3.1 C3.2 | r.1 D3.2 F3.2 A3.1 G3.1 | E3.3 G3.2 ~B3.2 | A3.5 r.2",
    "Am7 Dm7 Em7 Am")

market_pipe = tune("market pipe", *M, (62, 81),
    "r.3 A4.2 C5.1 ~D5.1 | E5.3! D5.1 C5.1 G4.2 | A4.2* r.3 A4.1 C5.1 | D5.5 r.2",
    "Dm7 C/E F6 G",
    "E5.2 C5.1 A4.2 r.2 | r.3 A4.2 C5.2 | B4.2 G4.1 B4.2 ~D5.2 | C5.6 r.1",
    "Am7 Dm7 Em7 Am")

market_shade = tune("market shade", *M, (53, 72),
    "r.7 | C4.3 ~B3.1 A3.1 G3.2 | B3.5 r.2 | r.3 G3.2 A3.2",
    "Am Fadd9 Em7 Am7",
    "C4.4 ~A3.1 D4.2 | B3.3 ~G3.2 r.2 | D4.3 C4.2 B3.1 A3.1 | G3.6 r.1",
    "Dm7 G Gsus G")

market_dance = tune("market dance", *M, (60, 81),
    "E4.2' G4.1 C5.2 G4.2 | A4.2 C5.1 D5.1! C5.1 A4.2 | B4.3 ~D5.2 G5.2 | E5.3 ~D5.2 C5.2",
    "C F6 G Am7",
    "D5.1' F5.2 E5.1 D5.1 C5.1 A4.1 | G4.2 E4.1 G4.1 A4.1 C5.2 | D5.3! ~C5.2 B4.1 G4.1 | E4.4 r.3",
    "Dm7 C/E Gsus,G C")

market_home = tune("market home", *M, (60, 81),
    "A4.2 C5.1 D5.2! C5.1 D5.1 | E5.3 ~D5.1 B4.1 G4.2 | C5.2 ~A4.1 G4.2 A4.1 F4.1 | E4.4 r.3",
    "Dm7 Em7 Fadd9 C/E",
    "r.1 A4.2 C5.1 D5.1 A4.1 G4.1 | E4.3 ~G4.2 r.2 | D4.2 G4.1 A4.2 ~G4.2 | F4.6 r.1",
    "F6 C/E G6 F6")


def river_market():
    s = Stage("river_market", 7, 1, .300, 62, every=4, give=.07, slow=2, by=1.35, strong=M[1])
    s.size = 136 * players.RATE  # Leave the last strings to ring in the room.
    cane = s.part("cane", 0, -.13, .44)
    ly = s.part("lyre", -4.1, .22, .29)
    lo = s.part("low strings", -5.8, wet=.31)
    hand = s.part("drum", -10.7, -.075, .26)
    edge = s.part("fingertips", -16.5, .10, .21)
    solo = s.part("bow", -.9, -.09, .37)
    fl = s.part("pipe", -2.4, .26, .48)

    def call(bar, line, strength):
        cane.sing(reed, line, bar, level=strength, air=.065, bright=2020,
                  scoop=.18, vibrato=(4.9, 14, .3), glide=.031, attack=.048,
                  formants=((470, 300, .82), (1010, 370, .46), (2100, 540, .13)))

    def step(bar, chords, level, sparse=False):
        figure(ly, s, lyre, chords, bar,
               [(0, "b", 1), (3, 1, .73), (5, 2, .8)] if sparse else
               [(0, "b", 1), (1.5, 0, .55), (2, 1, .7), (3, 2, 1), (4, 0, .55), (5, 1, .85)],
               level=level, low=53, high=69, floor=45, spread=.09,
               more=[(0, "b", 1), (.16, 1, .74), (.35, 2, .62), (4, 1, .62), (6, 0, .65)])
        roots(lo, s, chords, bar, 38, level, wood=CELLO, bright=1450, attack=.19, release=.2)

    def drum(bar, count, level):
        for i in range(count):
            u = (bar + i) * 7
            if i % 8 != 5:
                hand.hit(frame_low, u, level=level * (.68 if i % 4 == 0 else 1))
                edge.hit(frame_edge, u + 2.5, level=level * .37)
                edge.hit(frame_edge, u + 3, level=level * .78)
                if i % 4 in (1, 2):
                    hand.hit(frame_low, u + 5, level=level * .6)
            edge.hit(frame_edge, u + 6, level=level * .43)

    # Leave the first two bars to the reed and lyre. The little flourishes
    # answering the reed in the gaps belong to the lyre alone.
    tune_bars = market_call[0].split("|")
    for i, strength in enumerate((.79, .94, 1.05, .76)):
        call(4 * i, " ".join(tune_bars[4 * i : 4 * (i + 1)]), strength)
    plucks = [
        "0/F3/.8 .12/C4/.69 .27/A4/.55 3/F4/.5 5/C4/.56",
        "0/E3/.7 .16/G3/.52 2/C4/.65 3/E4/.83 4/G4/.72 5/E4/.54",
        "0/D3/.67 2/F3/.54 3/A3/.76 5/C4/.74 6/A3/.5",
        "0/G3/.78 2/D4/.58 4/B3/.61 5/E4/.74 6/D4/.82",
        "0/F3/.83 .13/C4/.76 .26/A4/.59 3/A3/.68 5/E4/.61",
        "0/C4/.63 1/A4/.72 2/G4/.64 3/C4/.57 5/E4/.63",
        "0/A3/.76 2/E4/.5 3/C4/.76 5/E4/.58",
        "0/G3/.76 .16/B3/.58 1/D4/.78 2/B4/.86 3/G4/.74 5/D4/.58",
        "0/D3/.79 1/A3/.63 3/C4/.74 4/A3/.53 5/F4/.71",
        "0/E3/.83 1.5/B3/.58 2/G4/.49 3/E4/.63 5/B3/.62 6/D4/.51",
        "0/F3/.75 2/C4/.56 3/F4/.75 4/A3/.52 5/C4/.59",
        "0/E3/.64 2/G3/.68 3/C4/.78 4/E4/.84 5/C4/.7 6/G3/.53",
        "0/G3/.58 2/D4/.52 3/G4/.54 5/B3/.57",
        "0/F3/.61 .15/C4/.5 .3/F4/.43 3/A3/.54 4/C4/.56 5/F4/.48",
    ]
    for bar, line in enumerate(plucks):
        for event in line.split():
            at, pitch, level = event.split("/")
            ly.hit(lyre, 7 * bar + float(at), players.read(pitch + ".1")[0][0].pitch, level=float(level))
    lo.sing(section, """
        D3.5 A2.2 | G2.6 r.1 | F2.4 ~A2.3 | C3.5 r.2
        A2.4 E3.2 r.1 | G2.5 B2.2 | D3.3 A2.2 C3.2 | E3.3 B2.2 G2.2
        F2.5 C3.2 | E3.4 r.3 | G2.3 D3.2 B2.2 | F2.6 r.1
    """, 2, wood=CELLO, players=3, centre=-.035, width=.41,
            bright=1680, breathy=.027, attack=.112, release=.19)
    drum(2, 11, .74)

    # The cello's reply comes twice. A high pipe crosses it the second time.
    for bar, strength in ((14, .95), (22, .6)):
        solo.sing(bowed, market_answer[0], bar, strength, wood=CELLO, bright=2100,
                  vibrato=(5.1, 18, .26), attack=.103, release=.17)
        step(bar, market_answer[1], .57, sparse=bar == 14)
    fl.sing(pipe, market_pipe[0], 22, .96, edge=.17)
    drum(18, 12, .59)

    # Shade. An octave lower, without the drum. Then back into the light.
    call(30, market_shade[0], .77)
    step(30, market_shade[1], .44, sparse=True)
    fl.sing(pipe, market_dance[0], 38, 1.1, edge=.24)
    step(38, market_dance[1], .69)
    drum(38, 18, .75)

    # Reprise with bowed strings beneath. An echo of the opening lengthens
    # the cadence. The lyre and the last of the bass are left to die away.
    call(46, " ".join(tune_bars[:8]), .98)
    call(54, market_home[0], .8)
    reprise = market_call[1].split()[:8]
    step(46, " ".join(reprise), .56)
    step(54, market_home[1], .45, sparse=True)
    chords = " ".join(reprise + market_home[1].split()[:4])
    hold(s.part("strings", -9, wet=.5), s, chords, 46, 2, 52, 66, each=2, bright=1900, attack=.25, release=.24)
    return s.finish(seconds=1.86, damp=.85, tune=("cane", "bow", "pipe"))


# A skirmish plays over another piece. Keep to D and A in the low strings
# and let the skins lead. The fourth bar can give way to Standards at 8s.
skirmish_chords = "D5 D5 D5 D5 D5"
skirmish_call = tune("skirmish call", 8, (0, 4), (43, 62),
    "D3.6 ~A2.2 | D3.4 r.4 | A2.8 | D3.4 ~A3.4 | D3.4 r.4", skirmish_chords)
skirmish_reply = tune("skirmish reply", 8, (0, 4), (43, 62),
    "r.2 A3.5 ~D3.1 | A2.6 r.2 | D3.6 A3.2 | D4.3 ~A3.5 | A2.6 r.2", skirmish_chords)


def skirmish(name, bows, rhythm, steps, fill):
    s = Stage(name, 8, 2, 60 / 112 / 2, 5, give=0, slow=0)
    s.size = 12 * players.RATE
    strings = s.part("bows", -2.7, wet=.32)
    # Short notes mark a pluck and a brush, longer ones a brush and rim.
    notes, _ = players.read(rhythm)
    for n in notes:
        if n.short:
            strings.hit(pizzicato, n.at, n.pitch + 12, level=n.level * .46)
    strings.sing(section, bows[0], 0,
                 wood=CELLO, players=4, width=.72, bright=2100, attack=.23, release=.2)
    strings.sing(section, "D2.14 r.2 | D2.4 A2.4 | A2.8 | D2.5 r.3", 0,
                 wood=CELLO, players=2, width=.32, bright=1370, attack=.27, release=.21)
    # A sharp breath before the last downbeat and the sound of fingers
    # on the skin between the blows of the hand.
    roll = s.part("roll", -13, .21, .4)
    roll.put(s.when(32) - 1.35, cymbal(3.3, 1.35))
    rim = s.part("rim", -13.7, -.24, .28)
    for n in notes:
        rim.hit(brush, n.at + .6, level=n.level)
        if not n.short and n.at < 32:
            rim.hit(frame_edge, n.at + 1.5, level=.71)
    skins = s.part("skins", 0, wet=.18)
    for bar, level in enumerate((.79, .62, .92, 1)):
        for at, kit, loud in (fill if bar == 3 else steps):
            skins.hit(kit, bar * 8 + at, level=level * loud, pan=-.11 if kit is frame_low else .16)
    skins.hit(frame_low, 32, level=.78)
    return s.finish(seconds=1.35, damp=.73)


def skirmish_a():
    return skirmish("skirmish_a", skirmish_call,
        "D2.2!' r.1 D3.1' A2.1' r.3 | D2.3 A2.1' D3.2' r.2 | D2.1' D3.1' A2.1' D3.1' D2.4 "
        "| A2.2' A2.2' D3.1' A2.1' D3.2! | D2.4! r.4",
        [(0, frame_low, .96), (1.5, frame_edge, .42), (3, tabor, .76), (4, frame_low, .65), (7, tabor, .44)],
        [(0, frame_low, .86), (2, tabor, .53), (4, frame_low, .72), (5, tabor, .5), (6, tabor, .68), (7, tabor, .83)])


def skirmish_b():
    return skirmish("skirmish_b", skirmish_reply,
        "r.2 A2.1' D3.1' D2.3 r.1 | A2.1' r.2 A2.1' D3.1' r.1 A2.2' | D2.5! D3.1' A2.2' "
        "| D3.1' A2.1' D3.1' r.2 D3.1' A2.2! | D3.3 r.5",
        [(0, tabor, .85), (.5, tabor, .49), (2, frame_low, 1), (5, tabor, .74), (6, frame_low, .66)],
        [(0, tabor, .9), (.5, tabor, .57), (2, frame_low, .82), (3, tabor, .71), (5, frame_low, .94), (5.5, tabor, .6)])


PIECES = {
    "river_market": river_market,
    "skirmish_a": skirmish_a,
    "skirmish_b": skirmish_b,
    "terrace": terrace,
    "pilgrim": pilgrim,
    "gaslight": gaslight,
    "skyline": skyline,
    "barrage": barrage,
    "laurel": laurel,
    "embers": embers,
}


# Tunes that are sung at the same time.
TOGETHER = [
    ("market answer", "market pipe"),
    ("terrace b, closing", "terrace b, the reed below"),
    ("terrace a", "terrace a, a line above"),
    ("pilgrim b", "pilgrim b, a second fiddle"),
    ("gaslight a", "gaslight a, the clarinet inside"),
    ("barrage a", "barrage a, high strings above"),
]


def check():
    bad = 0
    print(f"{'':36s} steps  leans")
    for name, (bar, strong, reach, line, chords) in TUNES.items():
        marks, steps, leans = faults(line, harmony(chords), bar, strong, *reach)
        print(f"{name:36s} {steps:5.0%}  {leans:5.0%}  {'; '.join(marks)}")
        bad += len(marks)
    for one, other in TOGETHER:
        bar, strong, _, line, _ = TUNES[one]
        marks = quarrels(line, TUNES[other][3], bar, strong)
        print(f"{one} with {other}: {'; '.join(marks) or 'no quarrel'}")
        bad += len(marks)
    return 1 if bad else 0


if __name__ == "__main__":
    args = sys.argv[1:]
    if args == ["--check"]:
        sys.exit(check())
    for name in args or PIECES:
        PIECES[name]()
