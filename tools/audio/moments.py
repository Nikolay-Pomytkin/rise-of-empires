"""Render what the game tells its player: news, cities, wonders, the race for land.

python3 tools/audio/moments.py [name ...]

All of it is in or near D, like the research and age chimes these join, so that
two of them never fight. Good news climbs, bad news falls, and what is only
information stays on one note.
"""

import numpy as np
from acoustics import (
    RATE, TAU, between, blank, click, horn, hump, main, metal, modes, noise, outdoors, place, pulse,
    rise, sound, stone, thump, time, wood,
)
from instruments import bell, drum, pluck, room


def hz(note):
    return 440 * 2 ** ((note - 69) / 12)


def hall(x, tail=1.1, wet=0.2):
    """The room the older chimes ring in."""
    out = np.concatenate([x, blank(0.6 * tail)])
    return room(out, tail, wet) * rise(time(len(out) / RATE)[: len(out)][::-1], 0.3)


def peal(pitch, seconds):
    """A cast bell: its hum, strike note and minor third, slightly out of true."""
    ratios = [0.5, 1, 1.183, 1.506, 2, 2.514, 2.662, 3.011, 4.166]
    falls = np.array([6, 4, 2.6, 1.9, 2.4, 1.2, 1.1, 0.9, 0.6]) * min(1, (420 / pitch) ** 0.5)
    levels = [0.35, 0.75, 0.55, 0.3, 0.8, 0.3, 0.26, 0.24, 0.14]
    x = modes(pitch, ratios, falls, levels, seconds, 0.0012)
    x += 0.7 * modes(pitch * 1.0017, ratios, falls, levels, seconds, 0.0012)
    place(x, 0, click(1800, 6500, 0.02), 0.22)
    return x


# A round of bells over the city for a match won. The piece of music follows.
@sound("won")
def won():
    x = blank(4.4)
    for i, note in enumerate([81, 78, 74, 69, 81, 78, 74, 69, 81]):
        place(x, 0.27 * i + between(-0.012, 0.012), peal(hz(note), 2.2), 0.62 if i % 4 else 0.8)
    place(x, 0, peal(hz(62), 3.6), 0.75)
    place(x, 1.62, peal(hz(62), 2.6), 0.6)
    return hall(x, 1.8, 0.26)


# And for one lost: a drum, and one great bell that is slow to die.
@sound("lost")
def lost():
    x = blank(4.6)
    place(x, 0, drum(55, 0.1), 1.1)
    place(x, 0.42, drum(52, 0.08), 0.7)
    place(x, 0.05, peal(hz(50), 4.3), 0.85)
    place(x, 2.1, drum(50, 0.06), 0.55)
    place(x, 2.12, peal(hz(45), 2.4), 0.4)
    return hall(x, 2.2, 0.28)


# Someone has laid a wonder's first stone: chisels, and a bare fifth beneath.
@sound("wonder_begun")
def wonder_begun():
    x = blank(2.3)
    for at, pitch, level in [(0, 960, 0.75), (0.24, 1010, 0.6), (0.48, 930, 0.8)]:
        place(x, at, metal(pitch * 2.1, 0.09, 0.8), 0.26 * level)
        place(x, at, stone(pitch, 0.8), 0.62 * level)
    place(x, 0.46, drum(73, 0.1), 0.62)
    place(x, 0.46, horn([(0, 1.35, hz(50), 0.62)], 1.75, 0.35), 0.4)
    place(x, 0.5, horn([(0, 1.3, hz(57), 0.55)], 1.7, 0.35), 0.34)
    return hall(x, 1.4, 0.24)


# The player's own wonder stands: two broad chords and bells on top.
@sound("wonder")
def wonder():
    x = blank(4.3)
    place(x, 0, drum(73, 0.16), 0.95)
    for note, level in [(43, 0.5), (55, 0.42), (59, 0.4), (62, 0.42), (67, 0.38)]:
        place(x, 0.02, horn([(0, 0.78, hz(note), 0.75)], 1.1, 0.5), level)
    place(x, 0.8, drum(73, 0.2), 1.15)
    for note, level in [(38, 0.5), (50, 0.46), (57, 0.42), (62, 0.42), (66, 0.42), (69, 0.4)]:
        place(x, 0.82, horn([(0, 2.1, hz(note), 0.95)], 2.6, 0.6), level)
    for i, note in enumerate([74, 78, 81, 86]):
        place(x, 0.86 + 0.13 * i, bell(hz(note), 2.6), 0.34)
    shine = noise(2.6, 3800, 9500) * rise(time(2.6), 0.75) * np.exp(-1.9 * np.maximum(0, time(2.6) - 0.8))
    place(x, 0.05, shine, 0.07)
    return hall(x, 2.0, 0.26)


# A rival's stands instead, or has beaten the player to it.
@sound("wonder_rival")
def wonder_rival():
    x = blank(2.8)
    place(x, 0, drum(65, 0.12), 0.85)
    for note, level in [(38, 0.5), (45, 0.44), (50, 0.42), (53, 0.36)]:
        place(x, 0.02, horn([(0, 0.62, hz(note), 0.75)], 0.95, 0.4), level)
    place(x, 0.66, drum(58, 0.12), 0.95)
    for note, level in [(34, 0.5), (46, 0.46), (50, 0.4), (53, 0.4)]:
        place(x, 0.68, horn([(0, 1.35, hz(note), 0.8)], 1.8, 0.4), level)
    return hall(x, 1.7, 0.25)


# A new city: a last peg driven home, and a horn and strings saying where.
@sound("founded")
def founded():
    x = blank(2.6)
    for at, level in [(0, 0.75), (0.17, 0.9)]:
        place(x, at, wood(330, 1.1, 0.09), level)
        place(x, at, thump(120, 0.08), 0.5 * level)
    place(x, 0.36, horn([(0, 0.26, hz(57), 0.62), (0.28, 1.15, hz(62), 0.85)], 1.8, 0.45), 0.72)
    for i, note in enumerate([50, 57, 62, 66, 69]):
        place(x, 0.64 + 0.045 * i, pluck(hz(note), 1.7), 0.42)
    return hall(x, 1.3, 0.2)


# A city taken: drums and a horn call going up.
@sound("taken")
def taken():
    x = blank(2.5)
    for at, pitch, level in [(0, 98, 0.75), (0.13, 98, 0.55), (0.26, 98, 0.65), (0.4, 73, 1.1), (1.0, 73, 0.8)]:
        place(x, at, drum(pitch, 0.3), level)
    call = [(0, 0.13, hz(57), 0.7), (0.14, 0.12, hz(57), 0.7), (0.27, 0.14, hz(62), 0.8), (0.42, 1.25, hz(69), 1)]
    place(x, 0, horn(call, 2.1, 0.62, 3), 0.8)
    place(x, 0.42, horn([(0, 1.2, hz(62), 0.85)], 1.6, 0.5), 0.5)
    return hall(x, 1.4, 0.22)


# A city of the player's fallen: the same call coming down, over a bell that jars.
@sound("fallen")
def fallen():
    x = blank(2.9)
    for at, pitch, level in [(0, 82, 1.1), (0.62, 65, 1.0)]:
        place(x, at, drum(pitch, 0.34), level)
    place(x, 0, bell(264, 1.3), 0.42)
    place(x, 0, bell(273, 1.3), 0.45)
    call = [(0.02, 0.3, hz(69), 1), (0.33, 0.29, hz(65), 0.95), (0.63, 1.3, hz(61), 0.95)]
    place(x, 0, horn(call, 2.3, 0.6, 3), 0.85)
    place(x, 0.63, horn([(0, 1.3, hz(55), 0.8)], 1.7, 0.45), 0.55)
    return hall(x, 1.5, 0.22)


def tock(pitch):
    x = wood(pitch, 1.25, 0.05)
    place(x, 0, metal(pitch * 2.6, 0.045, 0.7), 0.24)
    return x


def clock(x, at, count, gap):
    for i in range(count):
        place(x, at + gap * i, tock(880 if i % 2 else 1175), 0.62)


# The countdown to a win by land has begun, and it is the player's.
@sound("race")
def race():
    x = blank(2.4)
    clock(x, 0, 4, 0.25)
    place(x, 0, horn([(0, 0.44, hz(62), 0.75), (0.5, 0.44, hz(64), 0.8), (1.0, 0.85, hz(69), 0.95)], 2.2, 0.55), 0.75)
    place(x, 1.0, horn([(0, 0.85, hz(57), 0.8)], 1.2, 0.5), 0.45)
    place(x, 1.0, drum(73, 0.16), 0.75)
    return hall(x, 1.2, 0.18)


# Or it is a rival's, and there is something to be done about it.
@sound("race_rival")
def race_rival():
    x = blank(2.4)
    clock(x, 0, 4, 0.25)
    for at, level in [(0, 0.85), (0.5, 0.85), (1.0, 1.05)]:
        place(x, at, drum(65, 0.22), 0.75 * level)
        length = 0.8 if at == 1.0 else 0.3
        place(x, at, horn([(0, length, hz(50), 0.9 * level)], length + 0.4, 0.55), 0.6)
        place(x, at, horn([(0, length, hz(51 if at == 1.0 else 53), 0.9 * level)], length + 0.4, 0.55), 0.55)
    return hall(x, 1.2, 0.18)


# A countdown stopped: the clock runs down.
@sound("race_over")
def race_over():
    x = blank(2.2)
    at = 0.0
    for i in range(4):
        place(x, at, tock(1175 * 0.86**i), 0.62 * 0.86**i)
        at += 0.17 + 0.07 * i
    place(x, at, bell(hz(62), 1.0), 0.45)
    place(x, at, thump(98, 0.16), 0.4)
    return hall(x, 0.9, 0.16)


# Each of its last ten seconds.
@sound("tick")
def tick():
    x = blank(0.2)
    place(x, 0, tock(1175))
    return outdoors(x, 0.06, tail=0.14)


# A soldier or a citizen reports: a stick on a drum's rim, and one low string.
@sound("trained")
def trained():
    x = blank(0.7)
    for at, level in [(0, 0.6), (0.085, 0.9)]:
        place(x, at, wood(410, 0.9, 0.055), level)
        place(x, at, drum(196, 0.2)[: round(0.3 * RATE)] * pulse(0.3, 0.001, 0.24), 0.4 * level)
    place(x, 0.085, pluck(hz(57), 0.55), 0.5)
    return hall(x, 0.5, 0.12)


# A building is up: the last nail, and a small bell for the roof tree.
@sound("built")
def built():
    x = blank(1.2)
    for at, pitch, level in [(0, 295, 0.8), (0.15, 330, 1)]:
        place(x, at, wood(pitch, 1.2, 0.08), level)
        place(x, at, thump(118, 0.06), 0.4 * level)
    place(x, 0.17, bell(hz(69), 0.95), 0.33)
    place(x, 0.17, pluck(hz(62), 0.9), 0.4)
    return hall(x, 0.8, 0.14)


# No: two dull taps going down, with nothing ringing after.
@sound("refused")
def refused():
    x = blank(0.3)
    for at, pitch, level in [(0, 233, 0.85), (0.095, 175, 1)]:
        place(x, at, wood(pitch, 0.35, 0.085), level)
        place(x, at, thump(pitch * 0.55, 0.075), 0.45 * level)
        place(x, at, noise(0.04, 250, 1200) * pulse(0.04, 0.002, 0.035), 0.24 * level)
    return outdoors(x, 0.05, tail=0.1)


# Coins into a purse: a caravan home, or a deal struck at the market.
def purse(count):
    x = blank(0.62)
    at = 0.0
    for i in range(count):
        pitch = between(2150, 3300)
        coin = modes(pitch, [1, 1.41, 2.07, 2.71, 3.6], [0.2, 0.17, 0.12, 0.09, 0.06], [1, 0.7, 0.6, 0.35, 0.2], 0.24)
        place(x, at, coin, between(0.45, 0.85))
        place(x, at, click(3200, 9000, 0.006), 0.22)
        at += between(0.045, 0.095)
    place(x, at * 0.6, noise(0.16, 500, 2600) * hump(0.16, 0.06, 0.035), 0.12)
    return outdoors(x, 0.08, tail=0.2)


@sound("coins", -14)
def coins_1():
    return purse(5)


@sound("coins_2", -14)
def coins_2():
    return purse(4)


# A goal reached, and its reward: a hand drawn up across the strings.
@sound("goal")
def goal():
    x = blank(2.2)
    for i, note in enumerate([62, 66, 69, 74, 78, 81]):
        place(x, 0.062 * i, pluck(hz(note), 1.6), 0.5 + 0.04 * i)
    place(x, 0.37, bell(hz(86), 1.5), 0.3)
    place(x, 0.37, bell(hz(81), 1.5), 0.2)
    return hall(x, 1.3, 0.22)


# Word from abroad: one soft note on a bowl.
@sound("news")
def news():
    x = blank(1.7)
    for ratio, fall, level in [(1, 1.6, 1), (2.71, 0.8, 0.42), (5.18, 0.4, 0.16)]:
        place(x, 0, modes(hz(57), [ratio, ratio * 1.004], [fall, fall], [0.5, 0.5], 1.6, 0.006), level)
    place(x, 0, drum(98, 0.06), 0.24)
    return hall(x, 1.2, 0.2)


# Someone has said something: two small wooden notes.
@sound("chat")
def chat():
    x = blank(0.45)
    for at, note in [(0, 74), (0.085, 81)]:
        place(x, at, modes(hz(note), [1, 3.93, 9.2], [0.26, 0.09, 0.03], [1, 0.32, 0.1], 0.34, 0.001), 0.8)
    return hall(x, 0.5, 0.1)


if __name__ == "__main__":
    main()
