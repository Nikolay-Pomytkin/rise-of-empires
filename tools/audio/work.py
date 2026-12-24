"""Render a town at work: axes, picks, fields, mills, pumps and nets.

python3 tools/audio/work.py [name ...]
"""

import numpy as np
from acoustics import (
    RATE, TAU, between, blank, bubbles, click, far, grit, hump, main, metal, modes, noise,
    outdoors, place, pulse, rise, rng, rub, sound, stone, thump, time, voice, wander, wood,
)


# An axe: the trunk's short bright knock, the bite of the blade, a chip or two.
def chop(trunk, blows, chips):
    x = blank(blows[-1][0] + 0.45)
    for at, level in blows:
        place(x, at, wood(trunk * between(0.975, 1.03), 1.5, 0.062), 0.8 * level)
        place(x, at, noise(0.06, 520, 3300) * pulse(0.06, 0.0008, 0.045), 0.62 * level)
        place(x, at, thump(trunk * 0.31, 0.05), 0.3 * level)
        place(x, at, click(2200, 8800, 0.012), 0.6 * level)
        place(x, at + 0.01, noise(0.05, 1700, 6200) * pulse(0.05, 0.005, 0.04), 0.13 * level)
    small = lambda pitch, hard: wood(pitch, hard, 0.03)
    place(x, blows[-1][0] + 0.1, grit(0.26, chips, 900, 2300, 1.2, small), 0.13)
    return far(outdoors(x, 0.2, 0.34, 0.5, 2600), 20)


@sound("chop")
def chop_1():
    return chop(585, [(0, 1), (0.86, 0.9)], 4)


@sound("chop_2")
def chop_2():
    return chop(515, [(0, 0.95), (0.79, 1)], 6)


@sound("chop_3")
def chop_3():
    return chop(655, [(0, 1)], 3)


# A pick: steel's short ring, the rock giving, crumbs running down.
def pick(steel, rock, blows, crumbs):
    x = blank(blows[-1][0] + 0.6)
    for at, level in blows:
        place(x, at, metal(steel * between(0.98, 1.02), 0.12, 0.85, (1, 1.51, 2.32, 3.4)), 0.42 * level)
        place(x, at, stone(rock * between(0.94, 1.06), 1.0), 0.95 * level)
        place(x, at, thump(165, 0.05), 0.32 * level)
        place(x, at + 0.05, grit(0.42, crumbs, 800, 3400, 1.5), 0.24 * level)
    return far(outdoors(x, 0.22, 0.4, 0.55, 2900), 15)


@sound("pick")
def pick_1():
    return pick(2090, 860, [(0, 1), (0.94, 0.85)], 9)


@sound("pick_2")
def pick_2():
    return pick(1880, 1010, [(0, 0.9), (0.88, 1)], 12)


@sound("pick_3")
def pick_3():
    return pick(2240, 740, [(0, 1)], 14)


# A scythe through standing corn: the blade's sweep, the stalks falling over.
def reap(low, high, gap):
    x = blank(gap + 0.8)
    for at, level in [(0, 1), (gap, 0.88)]:
        k = between(0.93, 1.07)
        place(x, at, noise(0.62, low * k, high * k) * hump(0.62, 0.27, 0.105), 0.7 * level)
        stalks = noise(0.6, 2400, 8200) * (0.15 + 0.85 * wander(0.6, 0.022)) ** 2.4
        place(x, at + 0.08, stalks * hump(0.6, 0.26, 0.13), 0.55 * level)
        place(x, at + 0.4, noise(0.3, 260, 1400) * hump(0.3, 0.1, 0.06), 0.16 * level)
    return x


@sound("reap", -15)
def reap_1():
    return reap(1050, 4600, 1.12)


@sound("reap_2", -15)
def reap_2():
    return reap(930, 4100, 1.24)


# Pigs at the trough: grunts from deep in the throat, and snuffling.
def grunt(pitch, length, open_):
    t = time(length)
    f = pitch * (1 + 0.22 * np.sin(np.pi * t / length)) * (1 + 0.1 * wander(length, 0.018, -1, 1))
    phase = np.cumsum(f) / RATE
    source = 0.8 * (1 - 2 * (phase % 1)) + 0.75 * noise(length, 90, 3600)
    source *= 0.35 + 0.65 * np.abs(np.sin(np.pi * phase * 0.5)) ** 0.7
    x = voice(source, [(390 * open_, 150, 1), (930 * open_, 260, 0.55), (2150, 520, 0.2)])
    return x * rise(t, 0.035) * rise(t[::-1], 0.6 * length)


def pigs(grunts):
    x = blank(grunts[-1][0] + 0.6)
    for at, pitch, length, open_ in grunts:
        place(x, at, grunt(pitch, length, open_), 1)
        n = 0.22
        flutter = 0.5 + 0.5 * np.sin(TAU * between(21, 27) * time(n))
        place(x, at + length + 0.03, noise(n, 350, 2600) * flutter * hump(n, 0.09, 0.05), 0.045)
    return outdoors(x, 0.06, tail=0.22)


@sound("pigs", -15)
def pigs_1():
    return pigs([(0, 74, 0.21, 1), (0.42, 82, 0.15, 1.12), (0.66, 71, 0.27, 0.95)])


@sound("pigs_2", -15)
def pigs_2():
    return pigs([(0, 88, 0.17, 1.15), (0.72, 78, 0.24, 1.0)])


# Hammering, two more takes: nails going home, then a mallet and a plank.
@sound("build_2")
def build_2():
    x = blank(1.35)
    for i, at in enumerate([0, 0.27, 0.53, 0.8]):
        level = [0.8, 0.9, 1, 1][i]
        place(x, at, wood(300 + 9 * i, 1.4, 0.06), level)
        place(x, at, noise(0.05, 400, 2600) * pulse(0.05, 0.0008, 0.04), 0.45 * level)
        place(x, at, metal(2350 + 170 * i, 0.06, 0.8), 0.24 * level)
        place(x, at, thump(125, 0.06), 0.35 * level)
    return far(outdoors(x, 0.16, 0.3, 0.42, 2700), 18)


@sound("build_3")
def build_3():
    x = blank(1.5)
    for at, pitch in [(0, 208), (0.48, 221)]:
        place(x, at, wood(pitch, 1.2, 0.085))
        place(x, at, noise(0.06, 300, 1900) * pulse(0.06, 0.001, 0.05), 0.5)
        place(x, at, thump(98, 0.08), 0.45)
    place(x, 1.02, noise(0.1, 500, 2400) * hump(0.1, 0.07, 0.03), 0.14)
    for at, pitch, level in [(1.08, 342, 0.7), (1.125, 418, 0.4), (1.2, 366, 0.2)]:
        place(x, at, wood(pitch, 0.9, 0.09), level)
    return far(outdoors(x, 0.16, 0.3, 0.42, 2500), 18)


# A water wheel: paddles into the race, water off them, an axle that wants oil.
@sound("mill", -15)
def mill():
    n = 6.2
    t = time(n)
    x = noise(n, 330, 2300) * (0.55 + 0.45 * wander(n, 0.35)) * 0.2
    place(x, 0, bubbles(n, 520, 340, 2700), 0.5)
    for at in np.arange(0.35, n - 0.6, 0.83):
        at += between(-0.05, 0.05)
        place(x, at, noise(0.5, 260, 1900) * hump(0.5, 0.14, 0.09), 0.34)
        place(x, at + 0.02, wood(between(150, 172), 0.35, 0.13), 0.3)
    for at, a, b, level in [(0.9, 61, 84, 0.42), (2.6, 58, 79, 0.5), (4.3, 63, 87, 0.42)]:
        length = 0.62
        turn = rub(length, np.linspace(a, b, round(RATE * length)), [(430, 110, 1), (790, 190, 0.6), (1500, 420, 0.2)])
        place(x, at, turn * hump(length, 0.33, 0.15), level)
    return far(x * rise(t, 0.9) * rise(t[::-1], 1.2), 30)


# A sawmill with an engine: the frame's rasp down and up, then a board let go.
@sound("saw", -15)
def saw():
    x = blank(3.5)
    for i in range(6):
        at = 0.05 + 0.4 * i
        down = i % 2 == 0
        n = 0.38
        t = time(n)
        teeth = 0.45 + 0.55 * (np.sin(TAU * (92 if down else 104) * t + between(0, 6)) > 0.1)
        rasp = noise(n, 800 if down else 1150, 3900 if down else 4700) * teeth * np.sin(np.pi * t / n) ** 1.3
        place(x, at, rasp, 0.5 if down else 0.34)
        place(x, at, noise(n, 90, 340) * np.sin(np.pi * t / n), 0.22)
    for at, pitch, level in [(2.72, 262, 0.75), (2.79, 330, 0.45), (2.9, 291, 0.22)]:
        place(x, at, wood(pitch, 0.8, 0.13), level)
    return far(outdoors(x, 0.14, 0.3, 0.45, 2400), 35)


# A beam pump: it drops, knocks at the bottom, draws, and swallows.
@sound("pump", -15)
def pump():
    n = 5.0
    t = time(n)
    x = noise(n, 60, 230) * 0.1
    # A one-lung engine, firing when it feels like it.
    at = 0.1
    while at < n - 0.25:
        place(x, at, noise(0.11, 150, 850) * pulse(0.11, 0.006, 0.1), between(0.16, 0.3))
        place(x, at, thump(84, 0.09), 0.22)
        at += between(0.27, 0.36)
    for start in (0.15, 2.55):
        length = 0.75
        turn = rub(length, np.linspace(49, 76, round(RATE * length)), [(560, 140, 1), (1240, 330, 0.4), (290, 90, 0.7)])
        place(x, start, turn * hump(length, 0.4, 0.2), 0.5)
        place(x, start + 1.05, wood(118, 0.6, 0.2), 0.95)
        place(x, start + 1.05, thump(66, 0.2), 0.7)
        place(x, start + 1.06, metal(610, 0.2, 0.6, (1, 1.8, 2.9)), 0.13)
        place(x, start + 1.25, bubbles(0.85, 60, 170, 760, [0.4, 1, 0.8, 0.3]), 0.8)
    return far(x * rise(t, 0.25) * rise(t[::-1], 0.6), 30)


# The steam and steel ages' smelter: a drop hammer, its exhaust, rollers behind.
@sound("factory", -14)
def factory():
    n = 4.6
    t = time(n)
    x = noise(n, 70, 330) * (0.6 + 0.4 * wander(n, 0.3)) * 0.2
    for at, level in [(0.45, 1), (2.35, 0.9)]:
        place(x, at - 0.2, noise(0.2, 600, 2600) * hump(0.2, 0.15, 0.05), 0.1)
        place(x, at, thump(72, 0.3, 0.8), 1.05 * level)
        place(x, at, modes(318, [1, 1.59, 2.31, 3.17, 4.6], [0.3, 0.24, 0.2, 0.14, 0.1], [1, 0.8, 0.6, 0.4, 0.25], 0.4), 0.42 * level)
        place(x, at, click(700, 5200, 0.03), 0.5 * level)
        s = time(1.0)
        steam = noise(1.0, 1300, 6200) * rise(s, 0.07) * np.exp(-4.4 * s)
        place(x, at + 0.5, steam, 0.24 * level)
    return far(x * rise(t, 0.3) * rise(t[::-1], 0.8), 45)


# A refinery: steam let off somewhere, pipes ticking, something on the boil.
@sound("refinery", -16)
def refinery():
    n = 5.4
    t = time(n)
    x = noise(n, 80, 300) * 0.26 + noise(n, 500, 2100) * (0.4 + 0.6 * wander(n, 0.7)) * 0.11
    place(x, 0.7, noise(2.1, 1500, 5600) * hump(2.1, 0.7, 0.5), 0.17)
    place(x, 0.2, bubbles(n - 0.6, 26, 130, 520), 0.55)
    for at, pitch, level in [(1.9, 505, 0.3), (2.12, 540, 0.17), (3.9, 470, 0.24)]:
        place(x, at, metal(pitch, 0.22, 0.6, (1, 1.73, 2.6, 3.9)), level)
        place(x, at, click(800, 4200, 0.02), 0.6 * level)
    return far(x * rise(t, 0.9) * rise(t[::-1], 1.2), 50)


# A horse in its stall: it blows, and shifts a hoof on the boards.
@sound("snort", -15)
def snort():
    n = 0.78
    t = time(n)
    flutter = np.cumsum(27 - 15 * t / n) / RATE
    lips = (0.5 + 0.5 * np.cos(TAU * flutter)) ** 1.4
    x = blank(1.75)
    breath = noise(n, 260, 2500) * (0.25 + 0.75 * lips) * rise(t, 0.06) * np.exp(-3.4 * t) * rise(t[::-1], 0.1)
    place(x, 0, voice(breath, [(520, 380, 1), (1450, 800, 0.8), (2700, 1200, 0.3)]), 1)
    for at, pitch, level in [(1.12, 152, 0.16), (1.31, 187, 0.1)]:
        place(x, at, wood(pitch, 0.5, 0.1), level)
    return outdoors(x, 0.09, tail=0.28)


# Nets over the side: rope over the gunwale, the splash, the drip.
@sound("nets", -15)
def nets():
    x = blank(2.6)
    creak = rub(0.5, np.linspace(82, 131, round(RATE * 0.5)), [(640, 170, 1), (1320, 380, 0.4), (310, 110, 0.6)])
    place(x, 0, creak * hump(0.5, 0.26, 0.13), 0.3)
    place(x, 0.52, noise(0.6, 420, 3600) * hump(0.6, 0.12, 0.075), 0.6)
    place(x, 0.56, noise(0.9, 250, 1500) * hump(0.9, 0.24, 0.17), 0.3)
    place(x, 0.55, bubbles(1.8, 240, 380, 3000, [1, 0.8, 0.45, 0.25, 0.14, 0.08, 0.04]), 0.55)
    return far(x, 25)


if __name__ == "__main__":
    main()
