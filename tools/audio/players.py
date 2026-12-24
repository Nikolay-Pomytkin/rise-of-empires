"""Players for the newer pieces: each is given a whole phrase, not a note.

A phrase is one breath or one bow: slurred notes slide into each other, vibrato
arrives late and grows, the tone brightens as it is played louder, and bodies of
wood and brass colour it. `instruments.py` has the older players, which strike
every note alone.
"""

import re
import zlib

import numpy as np
from instruments import RATE, TAU, place, time
from scipy import signal

# Slow things (pitch, breath) are worked out this many samples apart.
STEP = 64
rng = np.random.default_rng(0)



def seed(name):
    """Chances and kept notes start afresh, so a piece is the same alone or in a row."""
    rng.bit_generator.state = np.random.default_rng(zlib.crc32(name.encode())).bit_generator.state
    for kit in Kit.all:
        kit.made.clear()
        kit.turn.clear()


NAMES = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}
TOKEN = re.compile(r"(~?)(?:([A-G])([#b]?)(\d)|r)\.(\d+(?:\.\d+)?)([!'*]*)$")


def hz(note):
    return 440 * 2 ** ((np.asarray(note, dtype=float) - 69) / 12)


class Note:
    __slots__ = ("at", "length", "pitch", "level", "slur", "short", "turn")

    def __init__(self, at, length, pitch, level=0.7, slur=False, short=False, turn=False):
        self.at, self.length, self.pitch, self.level = at, length, pitch, level
        self.slur, self.short, self.turn = slur, short, turn


def read(text, start=0.0):
    """Notes in a line of `D5.3 ~B4.2 r.1`: a pitch and its length in units.

    `~` slurs a note to the one before, `!` leans on it, `'` cuts it short and
    `*` turns it. Bars (`|`) are only for the eye. Returns the notes and where
    the line ends, in units.
    """
    notes, at = [], start
    for token in text.replace("|", " ").split():
        found = TOKEN.match(token)
        if not found:
            raise ValueError(f"not a note: {token!r}")
        slur, letter, sign, octave, length, marks = found.groups()
        length = float(length)
        if letter:
            pitch = 12 * (int(octave) + 1) + NAMES[letter] + {"": 0, "#": 1, "b": -1}[sign]
            notes.append(Note(at, length, pitch, 0.85 if "!" in marks else 0.7, bool(slur), "'" in marks, "*" in marks))
        at += length
    return notes, at


def smooth(t, width):
    return 0.5 - 0.5 * np.cos(np.pi * np.clip(t / max(width, 1e-5), 0, 1))


def drift(n, every, size):
    """A slow aimless wandering, `every` samples of the coarse clock apart."""
    points = max(4, n // max(1, every) + 3)
    knots = rng.normal(0, size, points)
    return np.interp(np.arange(n), np.linspace(0, n, points), knots)


def noise(n, low=None, high=None, order=2):
    x = rng.standard_normal(n + 400)
    if low and high:
        sos = signal.butter(order, [low, min(high, 0.48 * RATE)], "band", fs=RATE, output="sos")
    elif high:
        sos = signal.butter(order, high, "low", fs=RATE, output="sos")
    else:
        sos = signal.butter(order, low, "high", fs=RATE, output="sos")
    x = signal.sosfilt(sos, x)[400:]
    return x / max(np.std(x), 1e-9)


class Phrase:
    """The hands and the breath: pitch and strength over time for some notes.

    `notes` are in seconds from the start of the phrase.
    """

    def __init__(self, notes, attack=0.05, release=0.12, glide=0.045, tongue=0.55, scoop=0.0, vibrato=(5.3, 14, 0.28), swell=0.18, tail=0.35):
        notes = sorted(notes, key=lambda n: n.at)
        self.seconds = notes[-1].at + notes[-1].length + tail
        n = int(np.ceil(self.seconds * RATE / STEP)) + 2
        t = np.arange(n) * STEP / RATE
        pitch = np.full(n, float(notes[0].pitch))
        level = np.zeros(n)
        shake = np.zeros(n)
        onset = np.zeros(n)
        highest = max(x.pitch for x in notes)
        lowest = min(x.pitch for x in notes)
        rate, depth, delay = vibrato
        for i, note in enumerate(notes):
            after = notes[i + 1] if i + 1 < len(notes) else None
            joined = after is not None and after.slur
            held = note.length * (0.5 if note.short else 1.0)
            end = note.at + held
            on = (t >= note.at) & (t < (note.at + note.length if joined else end + 4 * release))
            s = t[on] - note.at
            pitch[t >= note.at] = note.pitch
            if note.turn and note.length > 0.2:
                # Up a step and back, before settling.
                quick = min(0.085, note.length / 5)
                step = 2 if (note.pitch % 12) not in (4, 11) else 1
                pitch[(t >= note.at + quick) & (t < note.at + 2 * quick)] += step
            # Higher notes are sung out a little, and long ones bloom.
            strength = note.level * (0.88 + 0.16 * (note.pitch - lowest) / max(1, highest - lowest))
            bloom = 1 - swell + swell * np.sin(np.pi * np.clip(s / max(held, 0.05), 0, 1) ** 0.8)
            if note.length < 0.3:
                bloom = np.ones_like(s)
            if note.slur and i:
                body = bloom
                body = body * (1 - 0.12 * np.exp(-((s / 0.03) ** 2)))
            else:
                start = attack * (0.75 if note.level > 0.8 else 1.0)
                body = bloom * (1 - (1 - smooth(s, start)) * (tongue if i and note.at - (notes[i - 1].at + notes[i - 1].length) < 0.02 else 1.0))
                onset[on] = np.maximum(onset[on], np.exp(-s / 0.03) * smooth(s, 0.012) * note.level)
                pitch[on] -= scoop * np.exp(-s / 0.028)
            if not joined:
                body = body * np.exp(-np.maximum(0, s - held + 0.4 * release) / (0.5 * release))
            level[on] = strength * body
            if note.length > 0.42 and not note.short:
                shake[on] = np.maximum(shake[on], smooth(s - delay, 0.45) * smooth(note.length - s, 0.12))
        # Slurs slide; everything else has the jump hidden in the tonguing.
        for note in notes:
            if note.slur:
                wide = max(1, int(glide * RATE / STEP))
                c = int(note.at * RATE / STEP)
                a, b = max(0, c - wide // 2), min(n, c + wide)
                if b - a > 2:
                    pitch[a:b] = pitch[a] + (pitch[b - 1] - pitch[a]) * smooth(np.arange(b - a) / (b - a - 1), 1)
        k = np.hanning(5)
        level = np.convolve(np.pad(level, 2, "edge"), k / k.sum(), "valid")
        beat = np.cumsum(rate * (1 + drift(n, 60, 0.05))) * STEP / RATE + rng.random()
        self.shake = shake * np.sin(TAU * beat)
        cents = depth * self.shake * (0.85 + drift(n, 90, 0.12)) + drift(n, 40, 2.2)
        self.fine_t = np.arange(int(self.seconds * RATE)) / RATE
        self.f = np.interp(self.fine_t, t, hz(pitch + cents / 100))
        self.level = np.interp(self.fine_t, t, np.maximum(level, 0))
        self.wave = np.interp(self.fine_t, t, self.shake)
        self.onset = np.interp(self.fine_t, t, onset)
        self.phase = np.cumsum(self.f) / RATE + rng.random()


def saw(phase, f):
    """A sawtooth with its corners rounded, so that it doesn't alias."""
    step = f / RATE
    t = phase % 1
    x = 2 * t - 1
    early = t < step
    u = t[early] / step[early]
    x[early] -= 2 * u - u * u - 1
    late = t > 1 - step
    u = (t[late] - 1) / step[late]
    x[late] -= u * u + 2 * u + 1
    return x


def body(x, peaks, dry=0.35):
    """Wood and air that ring at their own pitches: (Hz, width, strength)."""
    y = dry * x
    for f0, width, level in peaks:
        b, a = signal.iirpeak(f0, f0 / width, fs=RATE)
        y = y + level * signal.lfilter(b, a, x)
    return y


def low(x, cut, order=1):
    return signal.sosfilt(signal.butter(order, cut, "low", fs=RATE, output="sos"), x, axis=0)


def high(x, cut, order=1):
    return signal.sosfilt(signal.butter(order, cut, "high", fs=RATE, output="sos"), x, axis=0)


VIOLIN = [(285, 70, 0.6), (470, 90, 0.8), (690, 140, 0.55), (1050, 260, 0.5), (1650, 500, 0.35), (2700, 1000, 0.55)]
VIOLA = [(225, 60, 0.7), (370, 80, 0.8), (600, 130, 0.6), (900, 240, 0.5), (1400, 450, 0.32), (2200, 900, 0.4)]
CELLO = [(98, 30, 0.55), (175, 45, 0.9), (280, 70, 0.7), (520, 150, 0.55), (900, 300, 0.4), (1700, 800, 0.32)]


def bowed(notes, wood=VIOLIN, bright=4200, vibrato=(5.6, 25, 0.2), breathy=0.05, attack=0.085, release=0.16, glide=0.06):
    """One string player."""
    p = Phrase(notes, attack, release, glide, 0.5, 0.12, vibrato, 0.2)
    # The bow never holds a string perfectly still.
    rough = 1 + 0.0016 * noise(len(p.f), 8, 60)
    phase = np.cumsum(p.f * rough) / RATE
    string = saw(phase, p.f)
    dark, light = low(string, 0.38 * bright, 1), low(string, bright, 2)
    amount = np.clip(p.level, 0, 1)
    tone = (dark * (1 - 0.8 * amount) + light * (0.25 + 0.75 * amount)) * p.level
    hair = noise(len(tone), 900, 5200) * (p.level * breathy + 0.16 * p.onset * breathy * 5)
    return 0.42 * body(tone + hair * (0.6 + 0.4 * (phase % 1)), wood)


def section(notes, wood=VIOLA, players=5, width=0.6, centre=0.0, **how):
    """Several of them, never quite together, across the stage. Stereo."""
    out = None
    for i in range(players):
        late = rng.uniform(0, 0.028)
        off = rng.normal(0, 0.045)
        theirs = [Note(n.at + late + rng.uniform(0, 0.012), n.length, n.pitch + off, n.level * rng.uniform(0.9, 1.05), n.slur, n.short, n.turn) for n in notes]
        rate = rng.uniform(5.0, 6.1)
        x = bowed(theirs, wood, vibrato=(rate, 20, 0.16), **{"attack": 0.12, "release": 0.24, **how})
        pan = centre + width * (2 * i / max(1, players - 1) - 1) * 0.5
        if out is None:
            out = np.zeros((len(x) + round(0.1 * RATE), 2))
        place(out, 0, x, 1.15 / players**0.62, float(np.clip(pan, -1, 1)))
    return out


def pipe(notes, air=0.12, edge=0.3, vibrato=(4.9, 16, 0.28), scoop=0.18, attack=0.055, release=0.13, glide=0.035):
    """A flute: mostly one partial, breath that follows its pitch, a chiff."""
    p = Phrase(notes, attack, release, glide, 0.72, scoop, vibrato, 0.24)
    n = len(p.f)
    shake = 1 + 0.13 * p.wave
    a = p.level * shake
    x = a * np.sin(TAU * p.phase)
    for h, weight in [(2, edge), (3, 0.42 * edge), (4, 0.16 * edge), (5, 0.07 * edge)]:
        x += weight * a ** (1 + 0.55 * (h - 1)) * np.sin(TAU * h * p.phase + 0.6 * h)
    # Breath is noise, but the pipe answers it near its own notes.
    near = noise(n, 6, 190) * np.sin(TAU * p.phase) + 0.7 * noise(n, 6, 260) * np.sin(TAU * 2 * p.phase) + 0.45 * noise(n, 6, 330) * np.sin(TAU * 3 * p.phase)
    wash = noise(n, 1800, 6500)
    x += air * (0.5 * near + 0.17 * wash) * (0.35 * p.level + 0.65 * p.level**2)
    x += air * p.onset * (0.75 * near + 0.42 * wash)
    return 0.6 * x


def reed(notes, formants=((520, 260, 1.0), (1180, 380, 0.7), (2650, 800, 0.22)), bright=3400, vibrato=(5.0, 25, 0.28), scoop=0.45, air=0.03, attack=0.06, release=0.12, glide=0.055):
    """A cane reed on a pipe: buzzing, coloured like a vowel."""
    p = Phrase(notes, attack, release, glide, 0.6, scoop, vibrato, 0.22)
    buzz = 0.62 * saw(p.phase, p.f) - 0.45 * saw(p.phase + 0.36, p.f)
    a = np.clip(p.level * (1 + 0.1 * p.wave), 0, None)
    tone = (low(buzz, 0.4 * bright) * (1 - 0.6 * a) + low(buzz, bright, 2) * (0.3 + 0.7 * a)) * a
    tone += air * noise(len(tone), 900, 5000) * (a + p.onset)
    return 0.5 * body(tone, formants, 0.16)


def clarinet(notes, **how):
    """Hollow below: the even partials are missing down there."""
    p = Phrase(notes, how.get("attack", 0.045), how.get("release", 0.11), how.get("glide", 0.03), 0.62, 0.1, (5.1, 8, 0.35), 0.26)
    a = np.clip(p.level * (1 + 0.05 * p.wave), 0, None)
    register = np.clip((p.f - 233) / 500, 0, 1)
    x = a * np.sin(TAU * p.phase)
    for h in range(2, 13):
        even = 0.09 + 0.5 * register if h % 2 == 0 else 0.62
        keep = (h * p.f < 0.46 * RATE) * even / h**1.05
        x += keep * a ** (1 + 0.24 * (h - 1)) * np.sin(TAU * h * p.phase + 0.3 * h)
    x += 0.022 * noise(len(x), 1200, 5200) * (0.5 * a + 1.6 * p.onset)
    return 0.62 * low(x, 4800)


def horns(notes, players=2, bright=0.5, flare=1500, width=0.3, centre=0.0, attack=0.05, release=0.13):
    """Brass: the harder it is blown the more partials join. Stereo."""
    out = None
    for i in range(players):
        late = 0.007 * i + rng.uniform(0, 0.01)
        theirs = [Note(n.at + late, n.length, n.pitch + rng.normal(0, 0.03), n.level, n.slur, n.short, n.turn) for n in notes]
        p = Phrase(theirs, attack, release, 0.04, 0.72, 0.4, (5.0, 6, 0.5), 0.16)
        a = np.clip(p.level * (1 + 0.1 * np.exp(-((p.fine_t % 9) ** 2))), 1e-4, 1.1)
        mean = float(np.mean(p.f))
        x = np.zeros_like(a)
        steep = (1.06 - bright) * 0.42
        for h in range(1, 19):
            f = mean * h
            if f > 0.45 * RATE:
                break
            weight = 1 / (1 + (f / flare) ** 2.3) * (0.42 + 0.58 / (1 + ((f - 0.36 * flare) / (0.3 * flare)) ** 2))
            x += weight * a ** (1 + steep * (h - 1)) * np.sin(TAU * h * p.phase + 0.2 * h)
        x += 0.014 * noise(len(x), 400, 3800) * (a + 2 * p.onset)
        pan = centre + width * (2 * i / max(1, players - 1) - 1) * 0.5 if players > 1 else centre
        if out is None:
            out = np.zeros((len(x) + round(0.1 * RATE), 2))
        place(out, 0, x, 0.62 / players**0.7, float(np.clip(pan, -1, 1)))
    return out


def voices(notes, players=6, vowel=((420, 130, 1.0), (920, 190, 0.34), (2500, 420, 0.07)), width=0.8, centre=0.0):
    """A choir on one long vowel, well back. Stereo."""
    out = None
    for i in range(players):
        late = rng.uniform(0, 0.07)
        theirs = [Note(n.at + late, n.length, n.pitch + rng.normal(0, 0.09), n.level, n.slur or j > 0, n.short) for j, n in enumerate(notes)]
        p = Phrase(theirs, 0.3, 0.5, 0.12, 0.6, 0.0, (rng.uniform(4.7, 5.9), 24, 0.25), 0.2, 0.8)
        source = low(saw(p.phase, p.f), 1500, 1) * p.level + 0.04 * noise(len(p.f), 600, 4000) * p.level
        x = body(source, vowel, 0.04)
        if out is None:
            out = np.zeros((len(x) + round(0.15 * RATE), 2))
        place(out, 0, x, 1.3 / players**0.6, centre + width * (2 * i / (players - 1) - 1) * 0.5)
    return out


# ---- struck and plucked: single notes, a few of each kept to choose from ----


class Kit:
    """Remembers what it has made. The same note is never played twice running."""

    all = []

    def __init__(self, make, takes=3):
        self.make, self.takes, self.made, self.turn = make, takes, {}, {}
        Kit.all.append(self)

    def __call__(self, *key):
        turn = self.turn.get(key, -1) + 1
        self.turn[key] = turn
        slot = key + (turn % self.takes,)
        if slot not in self.made:
            self.made[slot] = self.make(*key)
        return self.made[slot]


def layer(level):
    """Three ways of striking, from soft to hard."""
    return round(min(0.95, max(0.35, level)) * 5) / 5


def string(note, level, seconds, spot, ring, bright, courses=1.0016, stiff=0.00004, click=0.05, wood=None):
    """A plucked or struck string: `spot` is where along it."""
    f = float(hz(note))
    t = time(seconds)
    x = np.zeros_like(t)
    spot = spot * rng.uniform(0.92, 1.08)
    for h in range(1, 40):
        fh = h * f * np.sqrt(1 + stiff * h * h)
        if fh > min(0.45 * RATE, 9500):
            break
        weight = np.sin(np.pi * h * spot) / h * np.exp(-((h * f) / (bright * (0.55 + 0.9 * level))) ** 1.1)
        if abs(weight) < 0.0008:
            continue
        # High partials die first, and high strings sooner than low ones.
        fall = ring * (220 / f) ** 0.45 / (1 + 0.16 * (h - 1) + 0.00016 * (h * f) ** 1.05 / 8)
        lift = np.exp(-6.9 * t / fall)
        both = np.sin(TAU * fh * t + rng.uniform(-0.2, 0.2)) + 0.7 * np.sin(TAU * fh * courses * t + rng.uniform(-0.3, 0.3))
        x += weight * both * (0.8 * lift + 0.2 * lift**0.35)
    n = round(0.03 * RATE)
    x[:n] += click * level * noise(n, 1200, 6500) * np.exp(-np.arange(n) / RATE / 0.004)
    if wood:
        x = body(x, wood, 0.6)
    x *= smooth(t, 0.0012) * smooth(t[::-1], 0.12)
    return x * level ** 0.8


LUTE = [(120, 40, 0.35), (240, 60, 0.5), (430, 110, 0.35), (780, 260, 0.2)]
lyre = Kit(lambda note, level: string(note, level, 2.3, 0.21, 2.1, 3300, 1.0021, 0.00003, 0.05, LUTE))
lute = Kit(lambda note, level: string(note, level, 2.0, 0.16, 1.7, 4300, 1.0026, 0.00005, 0.09, LUTE))
pizzicato = Kit(lambda note, level: string(note, level, 1.0, 0.24, 0.62, 1500, 1.0012, 0.00003, 0.03, CELLO))


def _felt(note, level):
    """A piano with cloth between its hammers and its strings."""
    f = float(hz(note))
    seconds = 3.6 if note < 72 else 2.6
    t = time(seconds)
    x = np.zeros_like(t)
    bright = 900 * (0.5 + 1.1 * level)
    for h in range(1, 28):
        fh = h * f * np.sqrt(1 + 0.00034 * h * h)
        if fh > 8500:
            break
        weight = np.exp(-(((h - 1) * f) / bright) ** 0.95) * (1 if h % 8 else 0.25) / h**0.55
        if weight < 0.001:
            continue
        fast = 2.6 * (261 / f) ** 0.5 / (1 + 0.22 * (h - 1))
        lift = 0.72 * np.exp(-6.9 * t / fast) + 0.28 * np.exp(-6.9 * t / (3.4 * fast))
        x += weight * lift * (np.sin(TAU * fh * t) + 0.55 * np.sin(TAU * fh * 1.0009 * t + 1) + 0.4 * np.sin(TAU * fh * 0.9993 * t + 2))
    n = round(0.05 * RATE)
    x[:n] += 0.28 * noise(n, 90, 900) * np.exp(-np.arange(n) / RATE / 0.011)
    return x * smooth(t, 0.004) * smooth(t[::-1], 0.2) * level**0.9 * 0.5


felt = Kit(_felt, 2)


def _bar(note, level, partials, ring, thud, motor=0.0):
    f = float(hz(note))
    fall = ring * (330 / f) ** 0.6
    t = time(min(4.0, 1.3 * fall))
    x = np.zeros_like(t)
    for ratio, weight, share in partials:
        if ratio * f < 0.45 * RATE:
            x += weight * level ** (0.4 * ratio**0.5) * np.sin(TAU * f * ratio * rng.uniform(0.999, 1.001) * t) * np.exp(-6.9 * t / (fall * share))
    n = round(0.02 * RATE)
    x[:n] += thud * level * noise(n, 200, 2600) * np.exp(-np.arange(n) / RATE / 0.003)
    if motor:
        x *= 1 - motor * (0.5 + 0.5 * np.sin(TAU * 4.6 * t + rng.uniform(0, 6)))
    return x * smooth(t, 0.0015) * smooth(t[::-1], 0.1) * level**0.7


marimba = Kit(lambda note, level: _bar(note, level, [(1, 1, 1), (3.93, 0.26, 0.24), (9.6, 0.07, 0.09)], 0.95, 0.12))
vibes = Kit(lambda note, level: _bar(note, level, [(1, 1, 1), (3.98, 0.16, 0.4), (10.2, 0.05, 0.12)], 4.2, 0.03, 0.34), 2)
celesta = Kit(lambda note, level: _bar(note, level, [(1, 1, 1), (2.0, 0.12, 0.6), (4.1, 0.2, 0.3), (8.3, 0.05, 0.1)], 1.9, 0.05), 2)


def _drum(pitch, level, ring, skin, slap, drop=0.5):
    """A stretched skin: its modes are not in tune with one another."""
    t = time(1.35 * ring)
    phase = pitch * (t + drop * 0.02 * (1 - np.exp(-t / 0.02)))
    x = np.zeros_like(t)
    for ratio, weight, share in [(1, 1, 1), (1.594, 0.62, 0.62), (2.136, 0.4, 0.48), (2.296, 0.28, 0.42), (2.653, 0.2, 0.34), (2.918, 0.14, 0.3)]:
        x += weight * (0.5 + 0.5 * level) ** ratio * np.sin(TAU * ratio * phase + rng.uniform(-0.3, 0.3)) * np.exp(-6.9 * t / (ring * share))
    n = min(len(t), round(0.09 * RATE))
    x[:n] += slap * noise(n, *skin) * np.exp(-np.arange(n) / RATE / 0.012) * level
    return x * smooth(t, 0.0012) * smooth(t[::-1], 0.03) * level


frame_low = Kit(lambda level: _drum(82, level, 0.85, (150, 1500), 0.2))
frame_edge = Kit(lambda level: _drum(218, level, 0.16, (900, 6200), 0.75, 0.1))
tabor = Kit(lambda level: _drum(141, level, 0.34, (400, 3800), 0.42))
bass_drum = Kit(lambda level: _drum(49, level, 1.25, (60, 700), 0.32, 0.9))


def _timpani(note, level):
    f = float(hz(note))
    t = time(2.4)
    x = np.zeros_like(t)
    for ratio, weight, fall in [(1, 1, 2.6), (1.504, 0.62, 2.1), (1.742, 0.18, 0.7), (2.0, 0.44, 1.5), (2.494, 0.22, 1.0), (2.98, 0.13, 0.7)]:
        x += weight * level ** (0.5 * ratio) * np.sin(TAU * f * ratio * t + rng.uniform(-0.4, 0.4)) * np.exp(-6.9 * t / fall)
    n = round(0.06 * RATE)
    x[:n] += 0.3 * level * noise(n, 80, 1300) * np.exp(-np.arange(n) / RATE / 0.012)
    return x * smooth(t, 0.002) * smooth(t[::-1], 0.2) * level


timpani = Kit(_timpani, 3)


def _snare(level):
    t = time(0.3)
    x = _drum(188, level, 0.13, (500, 5000), 0.3, 0.2)
    out = np.zeros_like(t)
    out[: min(len(x), len(t))] = x[: len(t)]
    wires = noise(len(t), 1500, 9000) * (0.75 * np.exp(-t / 0.05) + 0.25 * np.exp(-t / 0.013))
    return (0.75 * out + 0.42 * level**1.2 * wires) * smooth(t, 0.001) * smooth(t[::-1], 0.03)


snare = Kit(_snare, 5)


def _jingle(level):
    t = time(0.34)
    x = np.zeros_like(t)
    for _ in range(9):
        f = rng.uniform(4200, 11500)
        x += rng.uniform(0.3, 1) * np.sin(TAU * f * t + rng.uniform(0, 6)) * np.exp(-t / rng.uniform(0.03, 0.09))
    x += 1.2 * noise(len(t), 5000, 12500) * np.exp(-t / 0.028)
    return 0.16 * x * smooth(t, 0.002) * smooth(t[::-1], 0.05) * level


jingle = Kit(_jingle, 4)
shaker = Kit(lambda level: 0.2 * level * noise(round(0.11 * RATE), 3600, 10500) * np.sin(np.pi * np.linspace(0, 1, round(0.11 * RATE))) ** 1.6, 4)
brush = Kit(lambda level: 0.2 * level * noise(round(0.2 * RATE), 1900, 8800) * smooth(time(0.2), 0.012) * np.exp(-time(0.2) / 0.045), 4)


def cymbal(seconds, peak, level=1.0):
    """A cymbal rolled with soft sticks up to `peak`, then left to ring."""
    t = time(seconds)
    x = noise(len(t), 2600, 11500) + 0.5 * noise(len(t), 900, 4200)
    ring = sum(np.sin(TAU * f * t + rng.uniform(0, 6)) for f in rng.uniform(1400, 7600, 26)) * 0.09
    swell = np.where(t < peak, (np.maximum(t, 0) / max(peak, 0.01)) ** 2.2, np.exp(-(t - peak) / (0.28 * seconds)))
    return 0.14 * level * (x + ring) * swell * smooth(t, 0.01) * smooth(t[::-1], 0.4)


def bells(note, level, seconds=4.0):
    f = float(hz(note))
    t = time(seconds)
    x = np.zeros_like(t)
    for ratio, weight, fall in [(0.5, 0.3, 5), (1, 0.8, 3.4), (1.183, 0.45, 2.3), (1.506, 0.28, 1.7), (2, 0.75, 2.0), (2.66, 0.25, 1.0), (3.01, 0.22, 0.8), (4.17, 0.12, 0.5)]:
        x += weight * np.sin(TAU * f * ratio * t) * np.exp(-6.9 * t / fall)
    return 0.5 * level * x * smooth(t, 0.0015) * smooth(t[::-1], 0.3)


def pad(notes, seconds, level=0.5, cut=900, width=0.9, open_=0.5):
    """Soft electronic strings: a few saws a chord note, slowly opening."""
    n = round(seconds * RATE)
    out = np.zeros((n, 2))
    t = np.arange(n) / RATE
    for note in notes:
        for side in (-1, 1):
            for cents in rng.uniform(-7, 7, 2):
                f = np.full(n, float(hz(note + cents / 100))) * (1 + 0.0009 * np.sin(TAU * rng.uniform(0.1, 0.3) * t + rng.uniform(0, 6)))
                x = saw(np.cumsum(f) / RATE + rng.random(), f)
                soft = low(x, cut, 2)
                clear = low(x, 2.6 * cut, 2)
                sweep = open_ * (0.5 - 0.5 * np.cos(TAU * t / max(seconds, 1)))
                place(out, 0, (soft * (1 - sweep) + clear * sweep) * 0.13, level, side * width * 0.8)
    edge = smooth(t, min(1.6, seconds / 3)) * smooth(t[::-1], min(1.8, seconds / 3))
    return out * edge[:, None]


# ---- the room --------------------------------------------------------------


def hall(dry, seconds=2.4, before=0.022, damp=1.0):
    """What a hall answers: distinct first echoes, then a tail whose top dies first."""
    n = round(seconds * 1.15 * RATE)
    t = np.arange(n) / RATE
    out = np.zeros_like(dry)
    for side in range(2):
        tail = np.zeros(n)
        for lo, hi, share, level in [(60, 260, 1.05, 0.9), (260, 900, 1.0, 1.0), (900, 2600, 0.78, 0.8), (2600, 7000, 0.46, 0.5)]:
            band = level * np.sqrt(hi - lo) * noise(n, lo, hi, 1)
            tail += band * np.exp(-6.9 * t / (seconds * share * (damp if lo > 800 else 1)))
        tail *= smooth(t - before, 0.05)
        early = np.zeros(n)
        for _ in range(11):
            at = int(RATE * rng.uniform(0.009, 0.075))
            early[at] += rng.choice([-1, 1]) * rng.uniform(0.35, 1) * np.exp(-at / RATE / 0.045)
        early = low(early, 4200)
        answer = tail / np.linalg.norm(tail) + 0.5 * early / max(np.linalg.norm(early), 1e-9)
        # As loud as what it answers, for the pitches tunes are made of.
        gain = abs(np.fft.rfft(answer)) ** 2
        f = np.fft.rfftfreq(len(answer), 1 / RATE)
        answer /= np.sqrt(gain[(f > 200) & (f < 1200)].mean())
        # Each wall hears both sides, the near one more.
        mono = 0.72 * dry[:, side] + 0.28 * dry[:, 1 - side]
        out[:, side] = signal.oaconvolve(mono, answer)[: len(dry)]
    return out
