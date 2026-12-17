"""Original, offline instruments for Rise of Empires. No sample library required."""

from pathlib import Path

import numpy as np
import soundfile as sf
from scipy import signal

RATE = 32000
OUT = Path(__file__).resolve().parents[2] / "client/assets/audio"
TAU = 2 * np.pi
rng = np.random.default_rng(1841)


def time(seconds):
    return np.arange(round(RATE * seconds)) / RATE


def tone(phase):
    """Phase is in turns."""
    return np.sin(TAU * phase)


def band(x, low, high):
    return signal.sosfilt(
        signal.butter(2, [low, high], "band", fs=RATE, output="sos"), x
    )


def air(t, low, high):
    x = band(rng.standard_normal(len(t)), low, high)
    return x / max(np.std(x), 0.0001)


def taper(t, attack, release):
    return np.minimum(1, t / attack) * np.minimum(1, (t[-1] - t) / release)


def place(mix, at, voice, gain=1, pan=0):
    i = max(0, round(at * RATE))
    n = min(len(mix) - i, len(voice))
    if n <= 0:
        return
    if mix.ndim == 1:
        mix[i : i + n] += gain * voice[:n]
    else:
        angle = (pan + 1) * np.pi / 4
        mix[i : i + n, 0] += gain * np.cos(angle) * voice[:n]
        mix[i : i + n, 1] += gain * np.sin(angle) * voice[:n]


def room(x, tail, wet):
    """Decorrelated reflections with high frequency rolloff."""
    t = time(tail)
    for channel in x.T if x.ndim == 2 else [x]:
        ir = air(t, 135, 4700) * np.exp(-6.5 * t / tail)
        ir[: int(RATE * 0.021)] = 0
        ir /= np.linalg.norm(ir)
        channel += wet * signal.oaconvolve(channel, ir.astype("f"))[: len(x)]
    return x


def save(name, x, peak, rms, fade=0.025):
    x = x - x.mean(axis=0)
    # A narrow peak should not make a whole movement quieter.
    x *= min(rms / np.sqrt(np.mean(x * x)), 1.6 * peak / abs(x).max())
    x = (peak / np.tanh(1.8)) * np.tanh(x / peak)
    n = round(RATE * fade)
    x[-n:] *= np.linspace(1, 0, n).reshape(x[-n:].shape[:1] + (1,) * (x.ndim - 1))
    OUT.mkdir(exist_ok=True, parents=True)
    sf.write(OUT / (name + ".mp3"), x, RATE, compression_level=0.54)
    print(f"{name:16s} {len(x) / RATE:6.2f}s  {20 * np.log10(np.std(x)):5.1f} dB RMS")


def pluck(f, seconds, felt=False):
    """Paired lute courses or felt piano. The pick sets the harmonic notches."""
    t = time(seconds)
    x = np.zeros_like(t)
    pick = rng.uniform(0.13, 0.23)
    for h in range(1, min(16, int(12500 / f))):
        shift = h * f * (1 + h * h * (0.00018 if felt else 0.000032))
        partial = tone(shift * t) + 0.61 * tone(shift * t * 1.0023)
        weight = np.sin(h * pick * np.pi) / h ** (1.55 if felt else 1.1)
        decay = (0.71 if felt else 1.75) + 0.32 * h + 0.023 * h * h
        x += weight * partial * np.exp(-decay * t)
    x += air(t, 930, 3300 if felt else 7600) * 0.08 * np.exp(-92 * t)
    return x * taper(t, 0.006 if felt else 0.002, 0.09)


def wind(f, seconds):
    """Breath, a small approach to pitch and a delayed vibrato."""
    t = time(seconds)
    vibrato = tone(5.1 * t + 0.07 * tone(1.8 * t)) * np.minimum(1, t * 2.5)
    phase = f * (t + 0.00065 * np.exp(-32 * t) + vibrato * 0.00013)
    x = tone(phase) + 0.19 * tone(phase * 2) + 0.115 * tone(phase * 3)
    x += air(t, 1.8 * f, 5.8 * f) * (0.038 + 0.13 * np.exp(-15 * t))
    return x * (0.76 + 0.09 * vibrato + 0.14 * tone(t * 0.65)) * taper(t, 0.09, 0.19)


def bow(f, seconds, brass=False):
    """Ensemble with independent bow drift. Horns have a rounder attack."""
    t = time(seconds)
    x = np.zeros_like(t)
    swell = np.sin(np.pi * t / seconds)
    for detune in (-0.0037, 0.0003, 0.0042):
        phase = (
            f
            * (
                t * (1 + detune)
                + 0.00014 * tone(rng.uniform(4, 5) * t + rng.random())
                + 0.00083 * tone(0.43 * t + rng.random())
            )
            + rng.random()
        )
        for h in range(1, 8):
            weight = (
                1 / h**1.26
                if not brass
                else (0.85, 0.7, 0.45, 0.21, 0.15, 0.08, 0.03)[h - 1]
            )
            x += weight * tone(h * phase) * (0.62 + 0.38 * swell if h > 1 else 1)
    x += 0.04 * air(t, 600, 2900)
    return 0.35 * x * (0.58 + 0.42 * swell) * taper(t, 0.26 if brass else 0.43, 0.46)


def bell(f, seconds):
    t = time(seconds)
    x = sum(
        level * tone(f * ratio * t) * np.exp(-decay * t)
        for ratio, level, decay in [
            (1, 1, 1.7),
            (2.01, 0.45, 2.8),
            (2.756, 0.25, 3.4),
            (4.09, 0.18, 3.5),
            (5.41, 0.09, 5.4),
            (7.24, 0.07, 7),
        ]
    )
    return x * taper(t, 0.002, 0.09)


def drum(f, snap=0.12):
    t = time(1.1)
    phase = f * (t - 0.005 * np.exp(-58 * t))
    x = tone(phase) * np.exp(-6 * t) + 0.58 * tone(1.53 * phase) * np.exp(-12 * t)
    x += 0.32 * tone(2.13 * phase) * np.exp(-19 * t)
    x += snap * air(t, 400, 5600) * np.exp(-28 * t)
    return x * taper(t, 0.001, 0.06)
