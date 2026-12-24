"""Render the land itself: leaves, wind, rivers, surf, night, and what lives there.

python3 tools/audio/nature.py [name ...]

The five beds are stereo. Each fades in and out over `JOIN` seconds so that the
game can lay the next one over the end of the last: noise of the same strength
crossing on these curves keeps its strength, so no join is heard.
"""

import numpy as np
from acoustics import (
    RATE, TAU, between, blank, bubbles, far, hump, main, noise, outdoors, place, rise, rng, sound,
    time, wander,
)

JOIN = 3.0


def bed(seconds, side):
    """Two ears hearing the same weather: `side(gust)` makes one of them."""
    shared = wander(seconds, 2.6)
    ears = [side(0.65 * shared + 0.35 * wander(seconds, 2.1), pan) for pan in (-1, 1)]
    x = np.stack(ears, axis=1)
    t = time(seconds)
    ends = np.sin(np.pi / 2 * np.clip(t / JOIN, 0, 1)) * np.sin(np.pi / 2 * np.clip(t[::-1] / JOIN, 0, 1))
    return x * ends[:, None]


# Leaves: a dry high rustle that comes and goes, over soft moving air.
@sound("forest", -24)
def forest():
    n = 17.0

    def ear(gust, _):
        leaves = noise(n, 2300, 6800, 1) * (0.25 + 0.75 * gust) ** 2 * (0.75 + 0.25 * wander(n, 0.12))
        boughs = noise(n, 260, 1100, 1) * (0.35 + 0.65 * gust) ** 1.5
        return 0.5 * leaves + 0.62 * boughs

    return far(bed(n, ear), 30)


# Wind over open ground. Broad bands only: a narrow one would whistle.
@sound("wind", -24)
def wind():
    n = 19.0

    def ear(gust, _):
        x = noise(n, 90, 330, 1) * (0.5 + 0.5 * gust)
        x += 0.75 * noise(n, 240, 800, 1) * (0.18 + 0.82 * gust) ** 1.7
        x += 0.36 * noise(n, 700, 2300, 1) * gust**2.6
        return x

    return bed(n, ear)


# A river: thousands of small bubbles over a low steady run.
@sound("river", -24)
def river():
    n = 15.0

    def ear(gust, _):
        run = noise(n, 300, 3400, 1) * (0.8 + 0.2 * gust)
        near = bubbles(n, 420, 420, 4200, size=0.85) + 0.8 * bubbles(n, 260, 260, 1500, size=0.7)
        return 0.13 * run + near * (0.75 + 0.25 * wander(n, 0.6))

    return far(bed(n, ear), 20)


# Surf: each wave gathers, breaks and draws back hissing over the shingle.
@sound("sea", -24)
def sea():
    n = 21.0
    waves = [(1.8, 0.8, -0.4), (6.0, 1.0, 0.3), (10.5, 0.75, -0.1), (14.4, 0.95, 0.5)]

    def ear(gust, pan):
        x = 0.27 * noise(n, 110, 1300, 1) * (0.6 + 0.4 * gust)
        for at, size, where in waves:
            near = size * (1 + 0.28 * pan * where)
            swell = noise(5.0, 70, 420, 1) * hump(5.0, 2.0, 0.95)
            s = time(5.0)
            breaking = noise(5.0, 260, 3600, 1) * rise(s - 1.55, 0.7) * np.exp(-1.5 * np.maximum(0, s - 2.2))
            back = noise(5.0, 1700, 7200, 1) * rise(s - 2.1, 0.9) * np.exp(-1.25 * np.maximum(0, s - 3.0))
            place(x, at - 1.7 + 0.06 * pan * where, 0.55 * swell + 0.62 * breaking + 0.15 * back * rise(s[::-1], 0.8), near)
        return x

    return far(bed(n, ear), 35)


# Night: a few crickets at different distances, each keeping its own time.
@sound("night", -27)
def night():
    n = 17.0
    crickets = []
    for pitch, gap, level, pan in [(4180, 0.47, 1, -0.7), (4460, 0.56, 0.55, 0.8), (3890, 0.71, 0.42, 0.1), (4690, 0.64, 0.24, -0.2)]:
        x = blank(n)
        at = between(0, gap)
        while at < n - 0.3:
            # Three or four strokes of the wing to a chirp, now and then a rest.
            for stroke in range(rng.integers(3, 5)):
                s = time(0.021)
                wing = np.sin(TAU * pitch * (1 + between(-0.002, 0.002)) * s) * np.sin(np.pi * s / 0.021) ** 1.5
                place(x, at + 0.031 * stroke, wing, level * between(0.7, 1))
            at += gap * between(0.94, 1.07) if rng.random() > 0.08 else gap * between(2, 4)
        crickets.append((far(outdoors(x, 0.35, 0.3, 0.6, 6000)[: len(x)], 60 + 90 * (1 - level)), pan))

    def ear(gust, side):
        x = 0.034 * noise(n, 160, 900, 1) * (0.6 + 0.4 * gust)
        for cricket, pan in crickets:
            x = x + 0.115 * cricket * np.cos(np.pi / 4 * (1 - side * pan))
        return x

    return bed(n, ear)


def call(points, seconds, second=0.12, flutter=0.0):
    """A whistle through (time, pitch in Hz, strength) points."""
    at, pitch, level = np.array(points, dtype=float).T
    t = time(seconds)
    f = np.exp(np.interp(t, at, np.log(pitch)))
    breath = np.interp(t, at, level)
    # Corners in the strength would click.
    k = np.hanning(round(RATE * 0.007))
    breath = np.convolve(breath, k / k.sum(), "same")
    f = np.convolve(np.pad(f, len(k), "edge"), k / k.sum(), "same")[len(k) : -len(k)]
    f = f * (1 + 0.0025 * wander(seconds, 0.02, -1, 1))
    phase = np.cumsum(f) / RATE
    x = np.sin(TAU * phase) + second * np.sin(TAU * 2 * phase + 0.4) + 0.4 * second**1.5 * np.sin(TAU * 3 * phase)
    if flutter:
        breath = breath * (1 - 0.5 * flutter * (1 + np.sin(TAU * 47 * t)))
    return x * breath


def notes(list_):
    """Points for separate notes: (start, length, from Hz, to Hz, strength)."""
    points = [(0, list_[0][2], 0)]
    for start, length, a, b, level in list_:
        points += [
            (start, a, 0),
            (start + 0.18 * length, a + 0.2 * (b - a), level),
            (start + 0.7 * length, a + 0.75 * (b - a), 0.8 * level),
            (start + length, b, 0),
        ]
    return points


def from_a_tree(x, metres=45):
    return far(outdoors(x, 0.34, 0.4, 0.8, 4600), metres)


# Something like a blackbird: slow, round, low for a bird, and a scratch to end.
@sound("bird", -17)
def bird_1():
    phrase = [
        (0.0, 0.24, 1980, 2090, 0.9), (0.27, 0.17, 2480, 2360, 1), (0.47, 0.3, 1760, 1850, 0.95),
        (0.8, 0.13, 2210, 2600, 0.8), (0.95, 0.24, 2350, 2050, 0.9),
    ]
    x = call(notes(phrase) + [(1.6, 3000, 0)], 1.65, 0.08)
    end = [(0.0, 0.05, 4300, 5200, 0.6), (0.07, 0.05, 5600, 4500, 0.7), (0.14, 0.06, 4700, 5900, 0.5), (0.22, 0.05, 5200, 4100, 0.4)]
    place(x, 1.24, call(notes(end) + [(0.32, 4000, 0)], 0.34, 0.05, 0.7), 0.3)
    return from_a_tree(x)


# Something like a great tit: two notes, over and over, bright as a saw.
@sound("bird_2", -18)
def bird_2():
    phrase = []
    for i in range(4):
        phrase += [(0.31 * i, 0.12, 5150, 4950, 0.75), (0.31 * i + 0.145, 0.13, 3780, 3690, 1)]
    return from_a_tree(call(notes(phrase) + [(1.35, 3700, 0)], 1.4, 0.05), 60)


# Something like a chaffinch: a rattle running downhill, with a flourish.
@sound("bird_3", -18)
def bird_3():
    phrase, at = [], 0.0
    for i in range(9):
        length = 0.085 - 0.002 * i
        phrase.append((at, length, 5000 - 235 * i, 3950 - 170 * i, 0.55 + 0.05 * i))
        at += length + 0.045 - 0.002 * i
    phrase += [(at + 0.01, 0.1, 2700, 4250, 1), (at + 0.12, 0.13, 4300, 2650, 0.95)]
    return from_a_tree(call(notes(phrase) + [(at + 0.4, 2600, 0)], at + 0.45, 0.06), 55)


# Something like a robin: thin, quick, and never quite the same.
@sound("bird_4", -18)
def bird_4():
    phrase = [
        (0.0, 0.3, 4350, 4050, 0.7), (0.34, 0.07, 5900, 5300, 0.6), (0.43, 0.07, 4700, 5600, 0.7),
        (0.53, 0.22, 3350, 3150, 1), (0.8, 0.06, 5200, 4600, 0.6), (0.88, 0.06, 5700, 5000, 0.55),
        (0.96, 0.06, 5300, 4500, 0.5), (1.07, 0.32, 3850, 3560, 0.85),
    ]
    return from_a_tree(call(notes(phrase) + [(1.5, 3500, 0)], 1.55, 0.05), 65)


# A dove, a long way into the wood.
@sound("dove", -19)
def dove():
    x = blank(2.3)
    for at, length, a, b, level in [(0, 0.24, 415, 455, 0.6), (0.33, 0.62, 520, 440, 1), (1.08, 0.36, 445, 425, 0.75), (1.52, 0.38, 440, 415, 0.65)]:
        t = time(length)
        coo = call([(0, a, 0), (0.25 * length, 0.4 * a + 0.6 * max(a, b), level), (0.75 * length, b, 0.75 * level), (length, b * 0.97, 0)], length, 0.2)
        coo += 0.05 * noise(length, 380, 1100) * np.sin(np.pi * t / length) * level
        place(x, at, coo)
    return from_a_tree(x, 90)


# Gulls: a harsh cry thrown down from high to low, again and again.
def gull(cries):
    x = blank(cries[-1][0] + 0.7)
    for at, length, top, level in cries:
        t = time(length)
        f = top * np.interp(t / length, [0, 0.16, 0.42, 1], [0.72, 1.0, 0.93, 0.66])
        phase = np.cumsum(f * (1 + 0.012 * wander(length, 0.03, -1, 1))) / RATE
        body = sum(w * np.sin(TAU * h * phase + h) for h, w in [(1, 0.5), (2, 1), (3, 0.62), (4, 0.3), (5, 0.14), (6, 0.06)])
        body *= 1 - 0.32 * (0.5 + 0.5 * np.sin(TAU * between(31, 38) * t)) * (t / length)
        place(x, at, body * rise(t, 0.035) * rise(t[::-1], 0.45 * length) * level)
    return far(outdoors(x, 0.2, 0.5, 0.7, 3400), 110)


@sound("gull", -18)
def gull_1():
    return gull([(0, 0.52, 1120, 1), (0.62, 0.3, 1180, 0.85), (0.98, 0.27, 1165, 0.75), (1.31, 0.25, 1130, 0.6), (1.62, 0.24, 1090, 0.42)])


@sound("gull_2", -18)
def gull_2():
    return gull([(0, 0.34, 980, 0.8), (0.55, 0.7, 1060, 1)])


# An owl: one long hoot, a wait, and a shaken one.
@sound("owl", -19)
def owl():
    x = blank(3.6)
    for at, length, level, shake in [(0, 0.62, 0.85, 0), (1.5, 0.2, 0.5, 0), (1.92, 1.15, 1, 1)]:
        t = time(length)
        hoot = call([(0, 372, 0), (0.2 * length, 402, level), (0.7 * length, 396, 0.85 * level), (length, 368, 0)], length, 0.1)
        hoot *= 1 - 0.42 * shake * (0.5 + 0.5 * np.sin(TAU * 9.5 * t)) * rise(t, 0.3)
        hoot += 0.04 * noise(length, 300, 900) * np.sin(np.pi * t / length) * level
        place(x, at, hoot)
    return from_a_tree(x, 120)


if __name__ == "__main__":
    main()
