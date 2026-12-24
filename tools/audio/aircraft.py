"""Render the sounds of aircraft: engines overhead, bombs, guns that point up,
and the siren that says a raid is coming.

python3 tools/audio/aircraft.py [name ...]

biplanes, jets      a squadron in flight, the first until the Modern Age. It is
                    at its loudest 1.8 seconds in (`OVERHEAD` in scene.rs)
airfield            work: squadrons at home
bomb_falls          as a load of bombs is let go: they fall for 0.6 seconds
bomb, _2, _3        as it lands
flak, _2, _3        an anti-air gun's burst, one every half second
airburst, _2        its shells going off among the aircraft
shot_down           the last plane of a squadron: it hits the ground 2.35
                    seconds in (`bring_down` in aircraft.rs)
siren               aircraft on their way to something of the player's
"""

import acoustics
import numpy as np
from acoustics import (
    RATE, TAU, between, blank, click, far, grit, hump, main, metal, modes, noise, outdoors, place, pulse,
    rise, sound, thump, time, wander,
)
from instruments import band

AIR = 340.0


def overhead(voice, seconds, speed, height, aside, passes=0.5, ground=0.5):
    """What the ground hears of something flying over: `voice(t)` as it sounds
    beside it, pitched up as it comes and down as it goes, once straight and once
    off the ground, whose path is a little longer. The two sweep against each
    other, which is what makes a plane sound like a plane."""
    lead = 1.2
    t = np.arange(round((seconds + lead) * RATE)) / RATE - lead
    source = voice(t + lead)
    x = blank(seconds)
    when = time(seconds)
    along = speed * (when - passes * seconds)
    for ear, level in [(1.7, 1.0), (-1.7, ground)]:
        away = np.sqrt(along**2 + aside**2 + (height - ear) ** 2)
        x += level * np.interp(when - away / AIR + height / AIR, t, source) * height / away
    # Far off, only the low part of it carries.
    away = np.sqrt(along**2 + aside**2 + height**2)
    near = (height / away) ** 0.8
    dark = far(x, 260)
    return (x * near + dark * (1 - near)) * rise(when, 0.5) * rise(when[::-1], 0.7), along / away


def propeller(t, turns, rough):
    """One engine and its airscrew: exhausts firing a little unevenly, two blades
    slapping the air, and the wash behind."""
    pitch = turns * (1 + 0.004 * wander(t[-1] + 1 / RATE, 0.6, -1, 1)[: len(t)])
    phase = np.cumsum(pitch) / RATE + acoustics.rng.random()
    x = np.zeros_like(t)
    for h in range(1, 26):
        x += h**-0.75 * (1 + 0.5 * (h % 3 == 0)) * np.sin(TAU * h * phase + acoustics.rng.uniform(0, 6)) * (1 if h % 2 == 0 else 0.62)
    slap = np.exp(-7 * (phase * 2 % 1))
    x += rough * noise(len(t) / RATE, 250, 3600)[: len(t)] * (0.35 + slap)
    return x


# Three biplanes going over, no two engines quite in step. They cross a screen
# in about three seconds.
@sound("biplanes", -15)
def biplanes():
    n = 4.4
    x = blank(n)
    for turns, aside, passes, level in [(83, 25, 0.46, 1.0), (87.5, 60, 0.51, 0.8), (80.5, 45, 0.55, 0.75)]:
        one, _ = overhead(lambda t: propeller(t, turns, 0.42), n, 46, 75, aside, passes)
        x += level * one
    return x


# Fighter-bombers: a hiss and a whine coming, then the roar they leave behind.
# They cross it in two.
@sound("jets", -14)
def jets():
    n = 3.8
    x = blank(n)
    for passes, aside, level in [(0.36, 30, 1.0), (0.41, 70, 0.8), (0.46, 50, 0.7)]:
        roar, facing = overhead(lambda t: band(acoustics.rng.standard_normal(len(t)), 70, 1500) * 3.2, n, 190, 110, aside, passes)
        hiss, _ = overhead(lambda t: noise(t[-1] + 1 / RATE, 1100, 7000)[: len(t)], n, 190, 110, aside, passes)
        whine, _ = overhead(lambda t: np.sin(TAU * 2350 * t) + 0.6 * np.sin(TAU * 3120 * t), n, 190, 110, aside, passes)
        # The roar goes backwards, the whine forwards.
        x += level * (roar * (0.3 + 0.7 * (0.5 + 0.5 * facing)) + 0.2 * hiss * (0.6 - 0.4 * facing) + 0.07 * whine * (0.5 - 0.5 * facing))
    return x


# A squadron on its field, engines ticking over.
@sound("airfield", -15)
def airfield():
    n = 5.0
    t = time(n)
    x = blank(n)
    for turns, level in [(27, 1.0), (31, 0.7)]:
        phase = np.cumsum(turns * (1 + 0.03 * wander(n, 0.35, -1, 1))) / RATE
        fire = np.exp(-9 * (phase % 1)) * acoustics.rng.uniform(0.45, 1, int(phase[-1]) + 2)[phase.astype(int)]
        x += level * (fire * noise(n, 70, 900) + 0.4 * fire * noise(n, 900, 3200))
        x += 0.35 * level * np.sin(TAU * 2 * phase) * (0.6 + 0.4 * wander(n, 0.5))
    return far(x * rise(t, 0.7) * rise(t[::-1], 0.9), 35)


# A bomb on its way down, which takes 0.6 seconds: air through the fins, lower
# and lower, louder and louder.
@sound("bomb_falls", -16)
def bomb_falls():
    n = 0.66
    t = time(n)
    x = blank(n)
    for start, fall, level, wide in [(1750, 0.7, 1.0, 0.0), (1590, 0.74, 0.5, 0.05)]:
        f = start * np.exp(-fall * t / n) * (1 + 0.004 * wander(n, 0.05, -1, 1))
        phase = np.cumsum(f) / RATE
        swell = rise(t - wide, 0.5) ** 1.4
        x += level * swell * (np.sin(TAU * phase) + 0.16 * np.sin(TAU * 2 * phase))
        # Not a flute: the note is torn by the wind.
        x += 0.5 * level * swell * noise(n, 6, 90) * np.sin(TAU * phase)
    x += 0.35 * noise(n, 700, 3800) * rise(t, 0.66) ** 2
    return far(x * rise(t[::-1], 0.05), 60)


# And down: one every half second, so each is over quickly. Earth goes up and
# falls back.
def bomb(low):
    x = blank(1.7)
    place(x, 0, click(300, 7000, 0.05, 0.12), 0.8)
    place(x, 0, noise(0.55, 90, 1100) * pulse(0.55, 0.002, 0.5), 1.2)
    place(x, 0.004, thump(low, 0.8, 1.6), 1.1)
    place(x, 0.05, noise(0.8, 40, 300) * pulse(0.8, 0.04, 0.75), 0.7)
    place(x, 0.25, grit(0.7, 34, 700, 3600, 1.2), 0.12)
    return outdoors(x, 0.35, 0.5, 1.0, 1300)


@sound("bomb", squash=4)
def bomb_1():
    return bomb(41)


@sound("bomb_2", squash=4)
def bomb_2():
    return bomb(47)


@sound("bomb_3", squash=4)
def bomb_3():
    return bomb(44)


# An anti-air gun: two quick shots each half second, and the breech between.
def flak(rounds, low):
    x = blank(0.235 * rounds + 0.5)
    at = 0.0
    for i in range(rounds):
        level = between(0.85, 1)
        place(x, at, click(700, 9500, 0.02, 0.05), 0.85 * level)
        place(x, at, noise(0.14, 200, 1900) * pulse(0.14, 0.0008, 0.12), 1.0 * level)
        place(x, at + 0.002, thump(low * between(0.97, 1.03), 0.17, 1.1), 0.85 * level)
        place(x, at + 0.085, metal(1240 * between(0.98, 1.02), 0.05, 0.9), 0.14 * level)
        place(x, at + 0.13, metal(1720 * between(0.98, 1.02), 0.04, 0.8), 0.09 * level)
        at += between(0.215, 0.24)
    return outdoors(x, 0.24, 0.32, 0.6, 2300)


@sound("flak", squash=4)
def flak_1():
    return flak(2, 92)


@sound("flak_2", squash=4)
def flak_2():
    return flak(2, 98)


@sound("flak_3", squash=4)
def flak_3():
    return flak(2, 88)


# Its shell bursting high up: a crack made dull by the distance, and a puff.
def airburst(pitch):
    x = blank(0.9)
    place(x, 0, click(500, 5200, 0.022, 0.05), 0.6)
    place(x, 0, noise(0.3, 130, 1300) * pulse(0.3, 0.001, 0.24), 1.0)
    place(x, 0.002, thump(pitch, 0.24, 0.9), 0.6)
    place(x, 0.05, noise(0.5, 500, 2600) * hump(0.5, 0.12, 0.09), 0.16)
    return outdoors(far(x, 110), 0.4, 0.4, 0.8, 1500)


@sound("airburst", squash=4)
def airburst_1():
    return airburst(88)


@sound("airburst_2", squash=4)
def airburst_2():
    return airburst(101)


# One shot down: the engine coughs, screams and stops.
@sound("shot_down", -14)
def shot_down():
    n = 3.0

    def voice(t):
        turns = 95 * (1 + 0.75 * rise(t - 1.0, 2.4))
        phase = np.cumsum(turns) / RATE
        cough = 0.35 + 0.65 * (wander(t[-1] + 1 / RATE, 0.09)[: len(t)] > 0.42)
        x = sum(h**-0.7 * np.sin(TAU * h * phase + h) for h in range(1, 20))
        return (x + 0.5 * noise(t[-1] + 1 / RATE, 300, 3000)[: len(t)]) * np.convolve(cough, np.hanning(200) / 100, "same")

    x, _ = overhead(voice, n, 60, 60, 40, 0.75)
    place(x, 2.35, noise(0.5, 60, 700) * pulse(0.5, 0.004, 0.45), 1.6)
    place(x, 2.35, thump(55, 0.5, 1.3), 1.4)
    place(x, 2.4, modes(310, [1, 1.7, 2.9, 4.3], [0.3, 0.25, 0.2, 0.12], [1, 0.7, 0.5, 0.3], 0.4), 0.35)
    return outdoors(x, 0.18, 0.4, 0.8, 1600)


# A raid on its way: a siren wound up by hand, eased, wound up again and let go,
# somewhere in the town. Its two rows of ports are a minor third apart.
@sound("siren", -13.5)
def siren():
    n = 4.4
    t = time(n)
    wind = rise(t, 1.25) - 0.36 * rise(t - 1.35, 0.6) + 0.36 * rise(t - 1.95, 0.65) - 0.8 * rise(t - 2.85, 1.55)
    pitch = (150 + 290 * wind) * (1 + 0.003 * wander(n, 0.12, -1, 1))
    x = blank(n)
    for ports, level in [(1.0, 1.0), (1.2, 0.85)]:
        phase = np.cumsum(pitch * ports) / RATE + acoustics.rng.random()
        tone = sum(h**-1.05 * np.sin(TAU * h * phase + 0.6 * h) for h in range(1, 14))
        # Air let through in puffs, one for each port that passes.
        puffs = (0.5 + 0.5 * np.sin(TAU * phase)) ** 3
        x += level * (tone + 0.55 * puffs * noise(n, 500, 5200))
    # It is louder the faster it turns.
    x *= (0.12 + 0.88 * np.clip(wind, 0, 1)) ** 1.4 * rise(t, 0.15) * rise(t[::-1], 0.8)
    return outdoors(far(x, 55), 0.2, 0.38, 0.9, 2100)


if __name__ == "__main__":
    main()
