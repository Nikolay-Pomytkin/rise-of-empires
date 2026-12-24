"""Struck, rubbed, blown and wet things: the parts the newer sounds are built from.

Every sound draws its chances from a generator seeded by its own name, so one can
be changed and rendered again without touching the rest.
"""

import sys
import zlib

import instruments
import numpy as np
import soundfile as sf
from instruments import OUT, RATE, TAU, time
from measure import blocks
from scipy import signal

# Loudest tenth of a second of a finished effect, in LUFS, and its highest peak.
LOUDNESS = -12.5
PEAK = 0.76
# How far over that peak a sound may reach before it is turned down instead.
SQUASH = 2.2
# Silence before a sound, so that the encoder's own ringing starts from nothing.
LEAD = 0.009

rng = np.random.default_rng(0)
SOUNDS = {}


def seed(name):
    for generator in (rng, instruments.rng):
        generator.bit_generator.state = np.random.default_rng(zlib.crc32(name.encode())).bit_generator.state


def sound(name, loudness=LOUDNESS, squash=SQUASH):
    """Register a function that makes the effect `name`: one channel, or two."""

    def register(make):
        SOUNDS[name] = (make, loudness, squash)
        return make

    return register


def render(names):
    """Render the named sounds of this module, or all of them."""
    for name in names or SOUNDS:
        make, loudness, squash = SOUNDS[name]
        seed(name)
        try:
            finish(name, make(), loudness, squash)
        except ValueError as error:
            sys.exit(f"{name}: {error}")


def main():
    render(sys.argv[1:])


def finish(name, x, loudness, squash):
    """Trim, level by how loud it is heard to be, and encode."""
    x = signal.sosfilt(signal.butter(2, 28, "high", fs=RATE, output="sos"), x, axis=0)
    level = abs(x) if x.ndim == 1 else abs(x).max(axis=1)
    heard = np.flatnonzero(level > level.max() * 0.0011)
    x = x[: heard[-1] + 1]
    stereo = x.reshape(len(x), -1)
    moment = blocks(np.concatenate([np.zeros((3200, stereo.shape[1])), stereo]), RATE, 0.1, 0.01).max()
    x = x * 10 ** ((loudness - moment) / 20)
    # Round off the few highest peaks rather than turn the whole sound down.
    x *= min(1, squash * PEAK / abs(x).max())
    x = PEAK * np.tanh(x / PEAK)
    n = min(round(0.03 * RATE), len(x) // 4)
    fade = 0.5 + 0.5 * np.cos(np.linspace(0, np.pi, n))
    x[-n:] *= fade.reshape((n,) + (1,) * (x.ndim - 1))
    lead = np.zeros((round(LEAD * RATE),) + x.shape[1:])
    x = np.concatenate([lead, x])
    OUT.mkdir(exist_ok=True, parents=True)
    sf.write(OUT / (name + ".mp3"), x, RATE, compression_level=0.54)
    print(f"{name:16s} {len(x) / RATE:6.2f}s")


def place(mix, at, voice, gain=1, pan=0):
    """As in `instruments`, except that nothing may be cut off while it is still
    heard: that would click."""
    over = round(at * RATE) + len(voice) - len(mix)
    if over > 0 and abs(voice[-over:]).max() > 0.01 * abs(voice).max():
        raise ValueError(f"cut off {over / RATE:.3f} s early")
    instruments.place(mix, at, voice, gain, pan)


def blank(seconds, channels=1):
    n = round(RATE * seconds)
    return np.zeros(n) if channels == 1 else np.zeros((n, channels))


def between(low, high):
    return rng.uniform(low, high)


def noise(seconds, low=None, high=None, order=2):
    """Noise between two frequencies, its strength 1."""
    x = rng.standard_normal(round(RATE * seconds) + 400)
    if low and high:
        sos = signal.butter(order, [low, min(high, 0.48 * RATE)], "band", fs=RATE, output="sos")
    elif high:
        sos = signal.butter(order, min(high, 0.48 * RATE), "low", fs=RATE, output="sos")
    elif low:
        sos = signal.butter(order, low, "high", fs=RATE, output="sos")
    else:
        sos = None
    if sos is not None:
        x = signal.sosfilt(sos, x)
    x = x[400:]
    return x / max(np.std(x), 1e-9)


def rise(t, attack):
    """From nothing to one over `attack`, without a corner at either end."""
    return 0.5 - 0.5 * np.cos(np.pi * np.clip(t / max(attack, 1e-5), 0, 1))


def pulse(seconds, attack, fall):
    """Up over `attack`, then dying away: down 60 dB after `fall`."""
    t = time(seconds)
    return rise(t, attack) * np.exp(-6.9 * np.maximum(0, t - attack) / fall) * rise(t[::-1], 0.004)


def hump(seconds, at, width):
    """A swell that peaks `at` seconds in."""
    t = time(seconds)
    return np.exp(-(((t - at) / width) ** 2)) * rise(t, 0.01) * rise(t[::-1], 0.01)


def wander(seconds, every, low=0.0, high=1.0):
    """A value drifting between two levels, somewhere new each `every` seconds."""
    from scipy.interpolate import PchipInterpolator

    n = max(4, int(np.ceil(seconds / every)) + 3)
    at = np.arange(n) * every - every
    at[1:-1] += rng.uniform(-0.3, 0.3, n - 2) * every
    return PchipInterpolator(at, rng.uniform(low, high, n))(time(seconds))


def modes(pitch, ratios, falls, levels, seconds, attack=0.0005):
    """A struck thing ringing: each way it bends has its pitch, fall and strength."""
    t = time(seconds)
    x = np.zeros_like(t)
    for ratio, fall, level in zip(ratios, falls, levels):
        f = pitch * ratio
        if f < 0.47 * RATE:
            x += level * np.sin(TAU * f * t) * np.exp(-6.9 * t / fall)
    return x * rise(t, attack) * rise(t[::-1], 0.004)


def click(low, high, fall, seconds=None):
    """The moment of contact: a scrap of noise."""
    seconds = seconds or max(0.012, 1.2 * fall)
    return noise(seconds, low, high) * pulse(seconds, 0.0006, fall)


def wood(pitch, hard=1.0, fall=0.13):
    """A blow on a beam or a trunk."""
    k = rng.uniform(0.985, 1.015, 5)
    x = modes(
        pitch,
        np.array([1, 2.41, 3.93, 5.7, 8.1]) * k,
        fall * np.array([1, 0.62, 0.4, 0.28, 0.2]),
        [1, 0.62, 0.42 * hard, 0.25 * hard, 0.12 * hard],
        1.4 * fall,
    )
    place(x, 0, click(1500, 7500, 0.011 + 0.004 * hard), 0.36 * hard)
    return x


def stone(pitch, hard=1.0):
    """Stone cracking against something hard: almost no ring."""
    x = modes(
        pitch,
        np.array([1, 1.71, 2.63, 3.9, 5.3]) * rng.uniform(0.96, 1.04, 5),
        [0.05, 0.042, 0.032, 0.025, 0.018],
        [1, 0.8, 0.62, 0.45, 0.3],
        0.075,
    )
    place(x, 0, click(1200, 9000, 0.02), 0.6 * hard)
    return x


def metal(pitch, fall, bright=1.0, ratios=(1, 2.756, 5.404, 8.933, 13.34)):
    """A bar or a blade: the ratios are those of a free bar."""
    ratios = np.array(ratios) * rng.uniform(0.99, 1.01, len(ratios))
    steps = np.arange(len(ratios))
    return modes(pitch, ratios, fall / (1 + 0.75 * steps), bright**steps * 0.72**steps, 1.15 * fall)


def thump(pitch, fall=0.16, drop=0.4):
    """A low blow whose pitch sinks as it dies."""
    t = time(1.2 * fall)
    phase = pitch * (t + drop * 0.018 * (1 - np.exp(-t / 0.018)))
    return np.sin(TAU * phase) * np.exp(-6.9 * t / fall) * rise(t, 0.0012) * rise(t[::-1], 0.004)


def grit(seconds, count, low, high, early=1.6, blow=stone):
    """Small pieces falling, most of them soon."""
    x = blank(seconds + 0.12)
    for _ in range(count):
        at = seconds * rng.random() ** early
        place(x, at, blow(np.exp(between(np.log(low), np.log(high))), between(0.4, 1)), 0.7 * rng.random() ** 2 + 0.05)
    return x


def bubbles(seconds, rate, low, high, shape=None, size=1.35):
    """Water: each bubble rings at the pitch of its size and rises as it goes.

    `shape` weighs where in time they come. After van den Doel's model.
    """
    x = blank(seconds + 0.1)
    count = rng.poisson(rate * seconds)
    at = np.sort(rng.random(count)) * seconds
    if shape is not None:
        level = np.interp(at / seconds, np.linspace(0, 1, len(shape)), shape)
        at = at[rng.random(count) < level]
    for when in at:
        f = low * (high / low) ** (rng.random() ** size)
        radius = 3 / f
        damp = 0.13 / radius + 0.0072 * radius**-1.5
        t = time(min(0.09, 5.5 / damp))
        rising = 1 + between(0, 0.09) * damp * t
        level = (low / f) ** 0.55 * rng.random() ** 1.5
        place(x, when, np.sin(TAU * f * rising * t) * np.exp(-damp * t) * rise(t, 0.0009), level)
    return x[: round(RATE * seconds)]


def rub(seconds, pitch, bodies, jitter=0.09):
    """Something dry turning on something dry: it sticks and slips, and what it
    is part of answers. `pitch` is a value, or one a sample."""
    t = time(seconds)
    f = np.broadcast_to(pitch, t.shape) * (1 + jitter * wander(seconds, 0.045, -1, 1))
    phase = np.cumsum(f) / RATE
    # Slips are sudden: a pulse at each turn, of uneven strength.
    turn = np.floor(phase)
    strength = rng.uniform(0.35, 1, int(turn[-1]) + 2)[turn.astype(int)]
    teeth = strength * np.exp(-14 * (phase - turn))
    teeth -= np.mean(teeth)
    x = np.zeros_like(t)
    for f0, width, level in bodies:
        sos = signal.butter(1, [f0 - width / 2, f0 + width / 2], "band", fs=RATE, output="sos")
        x += level * signal.sosfilt(sos, teeth)
    return x / max(abs(x).max(), 1e-9)


def voice(x, formants):
    """What a throat makes of `x`."""
    y = np.zeros_like(x)
    for f0, width, level in formants:
        b, a = signal.iirpeak(f0, f0 / width, fs=RATE)
        y += level * signal.lfilter(b, a, x)
    return y


def far(x, metres):
    """The air takes the highest sounds first."""
    cut = 15000 / (1 + (metres / 45) ** 1.1)
    return signal.sosfilt(signal.butter(1, max(cut, 500), "low", fs=RATE, output="sos"), x, axis=0)


def outdoors(x, echoes=0.12, spread=0.22, tail=0.5, dark=3200):
    """Open ground: no walls, only a soft tail with a few thicker places in it
    where the sound comes back off trees and houses."""
    out = np.concatenate([x, blank(tail)])
    t = time(tail)
    shape = np.exp(-6.9 * t / tail)
    for _ in range(4):
        at = between(0.05, max(spread, 0.06))
        shape += between(0.3, 0.9) * np.exp(-3 * at / tail) * np.exp(-(((t - at) / between(0.012, 0.03)) ** 2))
    answer = noise(tail, 180, dark) * shape * rise(t - 0.012, 0.02) * rise(t[::-1], 0.03)
    out += echoes * signal.oaconvolve(out, answer / np.linalg.norm(answer))[: len(out)]
    return out


def horn(notes, seconds, bright=0.5, players=2):
    """Horns playing `notes` (start, length, pitch in Hz, strength) in one breath.

    The louder a horn is blown the more high partials it has, so each partial
    follows the player's breath at its own steepness.
    """
    x = blank(seconds)
    t = time(seconds)
    for player in range(players):
        breath, pitch = np.zeros_like(t), np.zeros_like(t)
        late = 0.012 * player + between(0, 0.008)
        for start, length, f, strength in notes:
            on = (t >= start + late) & (t < start + late + length)
            s = t[on] - start - late
            # A scoop up into the note, then the lips settle.
            pitch[on] = f * (1 - 0.018 * np.exp(-s / 0.022) + 0.002 * between(-1, 1))
            up = rise(s, 0.045) * (0.86 + 0.14 * np.exp(-s / 0.09))
            breath[on] = strength * up * rise(length - s, min(0.09, length / 3))
        pitch[pitch == 0] = np.interp(np.flatnonzero(pitch == 0), np.flatnonzero(pitch), pitch[pitch > 0])
        pitch *= 1 + 0.0035 * np.sin(TAU * between(4.6, 5.4) * t + between(0, 6)) * rise(t - 0.3, 0.4)
        phase = np.cumsum(pitch) / RATE + rng.random()
        for h in range(1, 17):
            # A bell flare passes 400 to 1500 Hz best.
            f = np.mean(pitch) * h
            body = 1 / (1 + (f / 1500) ** 2.2) * (0.45 + 0.55 / (1 + ((f - 520) / 420) ** 2))
            if f < 0.45 * RATE:
                x += body * breath ** (1 + (1.05 - bright) * 0.42 * (h - 1)) * np.sin(TAU * h * phase)
        x += 0.012 * noise(seconds, 500, 3500) * breath
    return x / players
