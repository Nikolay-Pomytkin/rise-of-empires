"""A piece of music on its way to a file: clock, harmony, who plays what, the room.

Whoever writes these pieces can't hear them. So every tune is checked by rule
(`faults`), and every player is set to a measured loudness, not a guessed one.
"""

import itertools
import re

import numpy as np
import players
import soundfile as sf
from instruments import OUT, RATE
from measure import blocks, integrated
from players import NAMES, Note, hall, read, smooth

# How loud a finished piece is (LUFS), like the pieces before, and its highest peak.
LOUDNESS = -16.4
PEAK = 0.7

KINDS = {
    "": (0, 4, 7), "m": (0, 3, 7), "5": (0, 7), "7": (0, 4, 7, 10), "m7": (0, 3, 7, 10), "maj7": (0, 4, 7, 11),
    "6": (0, 4, 7, 9), "m6": (0, 3, 7, 9), "add9": (0, 4, 7, 2), "madd9": (0, 3, 7, 2), "sus": (0, 5, 7),
    "7sus": (0, 5, 7, 10), "6sus": (0, 5, 7, 9),
}


class Chord:
    """`Gm7`, `D/F#`: its tones, its bass, and a way to lay it out."""

    def __init__(self, name):
        root, kind, bass = re.fullmatch(r"([A-G][#b]?)([a-z0-9]*)(?:/([A-G][#b]?))?", name).groups()
        degree = lambda n: (NAMES[n[0]] + {"": 0, "#": 1, "b": -1}[n[1:]]) % 12
        self.name, self.root = name, degree(root)
        self.tones = [(self.root + i) % 12 for i in KINDS[kind]]
        self.bass = degree(bass) if bass else self.root

    def low(self, floor, of=None):
        """The lowest bass note at or above `floor`."""
        return floor + ((self.bass if of is None else of) - floor) % 12

    def fifth(self, floor):
        return self.low(floor, self.tones[2] if len(self.tones) > 2 else self.tones[1])

    def lay(self, count, low, high, before=None):
        """`count` notes between two pitches, moving as little as they can from
        `before`, and never two voices together in bare fifths or octaves."""
        notes = [p for p in range(low, high + 1) if p % 12 in self.tones]
        needed = {self.tones[1]} | ({self.tones[3]} if len(self.tones) > 3 and count > 2 else set())
        best = None
        for some in itertools.combinations(notes, count):
            if any(not 3 <= b - a <= 9 for a, b in zip(some, some[1:])):
                continue
            cost = 4 * len(needed - {p % 12 for p in some}) + 2 * (count - len({p % 12 for p in some}))
            if before:
                cost += sum(abs(a - b) for a, b in zip(some, before))
                for i, j in itertools.combinations(range(count), 2):
                    same = (some[j] - some[i]) % 12 in (0, 7) and (some[j] - some[i]) == (before[j] - before[i])
                    cost += 5 * (same and some[i] != before[i])
            else:
                cost += abs(np.mean(some) - (low + high) / 2)
            if best is None or cost < best[0]:
                best = (cost, some)
        return best[1]


def harmony(text):
    """The chords of `G Em7 F,C D`: one a bar, or a comma between two halves."""
    return [[Chord(name) for name in bar.split(",")] for bar in text.split()]


def chord_at(chords, bar, unit):
    some = chords[int(unit // bar)]
    return some[int((unit % bar) * len(some) / bar)]


def faults(line, chords, bar, strong, low, high):
    """What a strict teacher marks in a tune over its chords, and what the tune is
    like: the share of steps, and of strong beats that lean on the next note."""
    notes, end = read(line)
    marks = []
    where = lambda n: f"bar {int(n.at // bar) + 1}"
    if end != len(chords) * bar:
        marks.append(f"{end / bar:.2f} bars over {len(chords)} of chords")
        return marks, 0, 0
    pitches = [n.pitch for n in notes]
    if min(pitches) < low or max(pitches) > high:
        marks.append(f"out of reach: {min(pitches)} to {max(pitches)}")
    if max(pitches) - min(pitches) > 19:
        marks.append(f"spans {max(pitches) - min(pitches)} semitones")
    steps = moves = leans = beats = 0
    for i, n in enumerate(notes[:-1]):
        after = notes[i + 1]
        breath = after.at - n.at - n.length > 0.01
        leap = after.pitch - n.pitch
        moves += 1
        steps += abs(leap) <= 2
        if abs(leap) > 12 or (abs(leap) in (6, 10, 11) and not breath):
            marks.append(f"{where(after)}: a leap of {leap}")
        if abs(leap) > 7 and not breath and i + 2 < len(notes) and (notes[i + 2].pitch - after.pitch) * leap > 0:
            marks.append(f"{where(after)}: no turning back after a leap")
    for beat in np.arange(0, end, bar):
        for s in strong:
            sounding = [i for i, n in enumerate(notes) if n.at <= beat + s < n.at + n.length]
            if not sounding:
                continue
            i = sounding[0]
            n, chord = notes[i], chord_at(chords, bar, beat + s)
            beats += 1
            if n.pitch % 12 in chord.tones:
                continue
            leans += 1
            if i + 1 == len(notes) or not 0 < abs(notes[i + 1].pitch - n.pitch) <= 2:
                marks.append(f"{where(n)}: {n.pitch} hangs over {chord.name}")
    last = notes[-1]
    if last.pitch % 12 not in chord_at(chords, bar, last.at).tones or last.length < bar / 3:
        marks.append("ends nowhere")
    return marks, steps / max(moves, 1), leans / max(beats, 1)


def ride(x, share=0.35):
    """A hand on the fader: loud stretches come down a third of the way to the
    middle and quiet ones up, slowly, because this plays under a game."""
    level = blocks(x, RATE, 3.0, 0.5)
    middle = np.median(level[level > level.max() - 25])
    gain = 10 ** (share * np.clip(middle - level, -9, 9) / 20)
    # The last chord may die away, and the first rise.
    k = np.hanning(9)
    gain = np.convolve(np.pad(gain, 4, "edge"), k / k.sum(), "valid")
    return np.interp(np.arange(len(x)) / RATE, np.arange(len(gain)) * 0.5 + 1.5, gain)


def quarrels(one, other, bar, strong):
    """Where two tunes sung at once clash on a strong beat, or walk side by side
    in bare fifths or octaves."""
    first, end = read(one)
    second, _ = read(other)
    marks, before = [], None
    for beat in np.arange(0, end, bar):
        for s in strong:
            pair = [next((n.pitch for n in notes if n.at <= beat + s < n.at + n.length), None) for notes in (first, second)]
            if None in pair:
                before = None
                continue
            gap = (pair[0] - pair[1]) % 12
            where = f"bar {int(beat // bar) + 1}"
            if gap in (1, 11):
                marks.append(f"{where}: {pair[0]} against {pair[1]}")
            wide = [abs(a - b) % 12 for a, b in (pair, before or pair)]
            if before and wide[0] == wide[1] and wide[0] in (0, 7) and pair[0] != before[0] and pair[1] != before[1]:
                marks.append(f"{where}: bare {'fifths' if wide[0] else 'octaves'}")
            before = pair
    return marks


class Part:
    """One player or group: its sound alone, and where it sits."""

    def __init__(self, stage, name, loud, pan, wet):
        self.stage, self.name, self.loud, self.pan, self.wet = stage, name, loud, pan, wet
        self.x = np.zeros((stage.size, 2), dtype="f")

    def put(self, seconds, voice, level=1.0, pan=None):
        i = max(0, round(seconds * RATE))
        n = min(len(self.x) - i, len(voice))
        if n < len(voice) and abs(voice[max(n, 0) :]).max() > 0.02 * abs(voice).max():
            raise ValueError(f"{self.name}: cut off at the end")
        if voice.ndim == 2:
            self.x[i : i + n] += level * voice[:n]
            return
        angle = ((self.pan if pan is None else pan) + 1) * np.pi / 4
        self.x[i : i + n, 0] += level * np.cos(angle) * voice[:n]
        self.x[i : i + n, 1] += level * np.sin(angle) * voice[:n]

    def hit(self, kit, unit, *key, level=0.7, pan=None, late=0.007):
        """Something struck or plucked, a hair off the beat."""
        level = float(np.clip(level + players.rng.normal(0, 0.035), 0.12, 1))
        when = self.stage.when(unit) + abs(players.rng.normal(0, late))
        kept = players.layer(level)
        self.put(when, kit(*key, kept), level / kept, pan)

    def sing(self, player, line, bar, level=1.0, up=0, tongue="bar", **how):
        """A line of notes from the start of `bar`, a breath at a time.

        `tongue`: which notes are begun afresh rather than slurred into, those on
        the `bar`, on every `beat`, or `all`.
        """
        stage = self.stage
        notes = read(line)[0] if isinstance(line, str) else [Note(*n) for n in line]
        for n in notes:
            n.at += bar * stage.bar
        breaths, breath = [], []
        for n in notes:
            if breath and n.at - breath[-1].at - breath[-1].length > 0.01:
                breaths.append(breath)
                breath = []
            breath.append(n)
        breaths.append(breath)
        for breath in breaths:
            first, last = breath[0].at, breath[-1].at + breath[-1].length
            start = stage.when(first)
            played = []
            for i, n in enumerate(breath):
                along = (n.at + n.length / 2 - first) / max(last - first, 1e-6)
                # A phrase rises to a point past its middle and settles.
                arc = 0.88 + 0.17 * np.sin(np.pi * along**1.25)
                at = stage.when(n.at) - start
                fresh = {"bar": stage.bar, "beat": stage.beat, "all": 1e-9}[tongue]
                joined = i > 0 and n.pitch != breath[i - 1].pitch and (n.at % fresh > 1e-6) and not n.short
                played.append(
                    Note(max(0.0, at + (players.rng.normal(0, 0.006) if i else 0)), stage.when(n.at + n.length) - start - at,
                         n.pitch + up, min(1.0, n.level * arc * level), n.slur or joined, n.short, n.turn)
                )
            self.put(start + 0.004, player(played, **how))


class Stage:
    """The clock and everyone on it."""

    def __init__(self, name, bar, beat, unit, bars, tail=4.5, every=4, give=0.035, slow=2, by=1.55, strong=(0,)):
        players.seed(name)
        self.name, self.bar, self.beat, self.bars, self.strong = name, bar, beat, bars, strong
        pace = np.full(bars * bar, float(unit))
        # The tempo leans forward and back a little and breathes where phrases end.
        pace *= 1 + 0.008 * np.interp(np.arange(len(pace)), np.linspace(0, len(pace), bars // 2 + 2), players.rng.normal(0, 1, bars // 2 + 2))
        for end in range(every, bars, every):
            pace[end * bar - beat : end * bar] *= 1 + give
        if slow:
            pace[-slow * bar :] *= 1 + (by - 1) * np.linspace(0, 1, slow * bar) ** 1.4
        self.times = np.concatenate([[0], np.cumsum(pace)]) + 0.04
        self.size = round((self.times[-1] + tail) * RATE)
        self.parts = {}

    def when(self, unit):
        """The second at which a unit falls."""
        if unit >= len(self.times) - 1:
            return float(self.times[-1] + (unit - len(self.times) + 1) * (self.times[-1] - self.times[-2]))
        return float(np.interp(unit, np.arange(len(self.times)), self.times))

    def part(self, name, loud, pan=0.0, wet=0.35):
        """A player `loud` decibels above the tune (below, if negative)."""
        self.parts[name] = Part(self, name, loud, pan, wet)
        return self.parts[name]

    def finish(self, seconds=2.4, damp=1.0, tune=()):
        """Set every part to its loudness, add the hall, level and write."""
        dry = np.zeros((self.size, 2))
        send = np.zeros((self.size, 2))
        lead, rest = np.zeros((self.size, 2)), np.zeros((self.size, 2))
        for part in self.parts.values():
            heard = integrated(part.x, RATE)
            if heard <= -69:
                continue
            x = part.x * 10 ** ((part.loud - 20 - heard) / 20)
            dry += x
            send += part.wet * x
            target = lead if part.name in tune else rest
            target += x
        mix = dry + hall(send, seconds, damp=damp)
        # Air and a seat some way back take the edge off the top.
        mix = players.high(0.68 * mix + 0.32 * players.low(mix, 1500), 32, 2)
        mix *= ride(mix)[:, None]
        for _ in range(3):
            mix *= 10 ** ((LOUDNESS - integrated(mix, RATE)) / 20)
            # Only the few highest peaks are rounded off.
            over = abs(mix) > 0.72 * PEAK
            knee = 0.72 * PEAK
            mix[over] = np.sign(mix[over]) * (knee + (PEAK - knee) * np.tanh((abs(mix[over]) - knee) / (PEAK - knee)))
        ends = smooth(np.arange(len(mix)) / RATE, 0.01) * smooth(np.arange(len(mix))[::-1] / RATE, 2.2)
        mix *= ends[:, None]
        OUT.mkdir(exist_ok=True, parents=True)
        sf.write(OUT / (self.name + ".mp3"), mix, RATE, compression_level=0.54)
        margin = ""
        if tune:
            a, b = blocks(lead, RATE, 0.4, 0.2), blocks(rest, RATE, 0.4, 0.2)
            sounding = a > np.percentile(a, 95) - 14
            gap = (a - b)[sounding]
            margin = f"  tune over the rest: {np.median(gap):+.1f} dB, a tenth of the time under {np.percentile(gap, 10):+.1f}"
        print(f"{self.name:10s} {len(mix) / RATE:6.1f}s{margin}")
        return mix
