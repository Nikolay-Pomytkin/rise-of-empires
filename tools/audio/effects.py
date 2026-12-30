"""Render mono point sources and short earcons, using the score's acoustic palette."""

import numpy as np
from instruments import (
    RATE,
    air,
    bell,
    drum,
    place,
    pluck,
    rng,
    room,
    save,
    taper,
    time,
    tone,
)


def sound(name, seconds, tail=0.34, wet=0.18):
    x = np.zeros(round(RATE * seconds))
    yield x
    save(name, room(x, tail, wet), 0.73, 0.14)


def knock(f, hard=1):
    t = time(0.21)
    x = tone(f * t) + 0.6 * tone(1.63 * f * t) + 0.32 * tone(2.71 * f * t)
    x = x * np.exp(-46 * t) + 0.54 * hard * air(t, 670, 8600) * np.exp(-108 * t)
    return x * taper(t, 0.0006, 0.04)


def scrape(a, b, decay, seconds=0.45):
    t = time(seconds)
    return air(t, a, b) * np.exp(-t * decay) * taper(t, 0.006, 0.04)


def ring(f, length=0.7):
    t = time(length)
    return sum(
        tone(f * ratio * t) * np.exp(-t * decay)
        for ratio, decay in [(1, 10), (1.46, 13), (2.95, 17), (4.32, 24)]
    ) * taper(t, 0.0007, 0.04)


def controls():
    for x in sound("select", 0.23):
        place(x, 0, knock(620, 0.5))
        place(x, 0.025, pluck(880, 0.18), 0.36)
    for x in sound("order", 0.32):
        place(x, 0, knock(435))
        place(x, 0.064, knock(643, 0.3), 0.67)
        place(x, 0.064, ring(1173, 0.18), 0.14)
    for x in sound("research", 1.9, 1.35, 0.32):
        for i, f in enumerate([587, 880, 1174]):
            place(x, 0.13 * i, bell(f, 1.45), 0.64**i)
    for x in sound("age", 3.45, 2.4, 0.36):
        place(x, 0.08, drum(73), 0.8)
        for i, f in enumerate([294, 440, 587, 740, 880]):
            place(x, i * 0.145, pluck(f, 2.4), 0.74)
            place(x, i * 0.145, bell(f / 2, 2.65), 1 - 0.12 * i)
    for x in sound("alarm", 1.85, 0.93, 0.28):
        for at in [0, 0.38]:
            place(x, at, drum(104, 0.41), 0.89)
            place(x, at, bell(264, 1.35), 0.53)
            place(x, at, bell(271, 1.35), 0.61)


def combat():
    for x in sound("bow", 0.56):
        place(x, 0, knock(300, 1.6))
        place(x, 0.012, pluck(157, 0.31), 0.34)
        t = time(0.43)
        place(
            x, 0.026, air(t, 1250, 6400) * np.exp(-(((t - 0.088) / 0.064) ** 2)), 0.63
        )
    for x in sound("siege", 1.13):
        for i in range(9):
            place(x, i * 0.022, knock(184 + 16 * i), 0.38)
        place(x, 0.19, drum(90, 0.42), 0.94)
        place(x, 0.21, scrape(210, 2000, 5), 0.55)
    for x in sound("hit", 0.35):
        place(x, 0, knock(200, 2))
        place(x, 0.012, ring(1270, 0.28), 0.11)
        place(x, 0.019, scrape(400, 2200, 39), 0.55)
    for x in sound("clash", 0.73, 0.6):
        place(x, 0, ring(849), 0.5)
        place(x, 0.003, ring(1134), 0.35)
        place(x, 0.014, knock(292, 3))
        place(x, 0.029, scrape(1300, 7000, 17), 0.5)
    for key, pitch, length in [
        ("shot", 170, 0.71),
        ("cannon", 91, 1.65),
        ("blast", 69, 2.08),
    ]:
        for x in sound(key, length, length * 0.86, 0.32):
            place(x, 0.001, scrape(700, 10200, 56), 0.83)
            for i in range(5):
                place(
                    x,
                    rng.uniform(0, 0.034),
                    scrape(pitch, 9 * pitch, 16 / length),
                    0.62,
                )
            place(x, 0.018, drum(pitch, 0.4), 1.12)
            place(x, 0.046, scrape(37, pitch * 1.65, 5 / length, length), 0.95)
            place(x, 0.135, scrape(180, 2400, 11 / length, 0.83), 0.29)
            if key == "blast":
                for _ in range(22):
                    at = rng.uniform(0.16, 1.1)
                    place(x, at, knock(rng.uniform(240, 1750)), 0.31 * (1.2 - at))
    for x in sound("collapse", 2.88, 1.23, 0.35):
        place(x, 0, scrape(62, 340, 1.72, 2.1))
        for i in range(84):
            at = rng.uniform(0, 2.35)
            place(
                x,
                at,
                knock(rng.uniform(92, 800), 1.63),
                rng.uniform(0.18, 0.78) * (1 - at / 2.6),
            )
        place(x, 0.37, scrape(40, 121, 2.36, 2), 1.2)
        place(x, 0.43, scrape(440, 2100, 2.4, 2), 0.24)


def settlement():
    for x in sound("step", 0.36, 0.2, 0.09):
        # Heel compresses the earth, then the sole rolls onto loose grit.
        t = time(0.28)
        place(x, 0, air(t, 62, 175) * taper(t, 0.018, 0.06) * np.exp(-26 * t))
        place(x, 0.025, scrape(155, 720, 19), 0.47)
        place(x, 0.052, scrape(810, 4650, 14), 0.19)
        for _ in range(9):
            place(x, rng.uniform(0.035, 0.14), scrape(900, 5600, 170, 0.06), 0.13)
    rng.bit_generator.state = np.random.default_rng(1842).bit_generator.state
    for x in sound("hoof", 0.48):
        for at, f in [(0, 158), (0.064, 251), (0.22, 137)]:
            place(x, at, knock(f, 0.86))
            place(x, at + 0.009, scrape(100, 340, 23), 0.32)
    # Keep only the first knock for a visible hammer strike. Still draw the
    # other two outside the buffer to preserve the shared seed below.
    for x in sound("build", 0.30):
        for at in [0.009, 0.33, 0.72]:
            place(x, at, knock(rng.uniform(234, 310), 1.56))
            place(x, at + 0.007, knock(124), 0.62)
            place(x, at + 0.045, scrape(570, 2760, 15), 0.14)
    for x in sound("forge", 1.84, 0.67):
        for at, f in [(0, 788), (0.61, 707)]:
            place(x, at, knock(302, 2.6))
            place(x, at, ring(f), 0.58)
            place(x, at + 0.005, ring(1.31 * f), 0.32)
        place(x, 0.89, scrape(900, 7400, 5, 0.92), 0.26)
    for x in sound("market", 4.24, 0.54, 0.28):
        # A diffuse crowd at a distance with a closer cart, dishes and coins.
        t = time(4.21)
        bed = (
            0.38 * air(t, 190, 570)
            + 0.28 * air(t, 710, 1030)
            + 0.11 * air(t, 1000, 3300)
        )
        place(x, 0, bed * taper(t, 0.65, 1.02), 0.24)
        for _ in range(80):
            t = time(rng.uniform(0.13, 0.48))
            f = rng.uniform(120, 238)
            phase = f * (t + 0.003 * tone(t * rng.uniform(1.2, 2.7)))
            formant = rng.uniform(440, 1370)
            vowel = sum(
                tone(phase * k) * np.exp(-(((f * k - formant) / 195) ** 2))
                for k in range(2, 11)
            )
            place(x, rng.uniform(0.13, 3.57), vowel * taper(t, 0.13, 0.22), 0.021)
        for at in [0.67, 0.76, 1.85, 2.9, 3.07]:
            place(x, at, knock(370), 0.19)
            place(x, at, ring(rng.uniform(1150, 1680)), 0.103)
        for at in [1.02, 1.17, 1.28, 1.41]:
            place(x, at, knock(132, 0.26), 0.37)
        for at in [2.04, 2.12, 2.22]:
            place(x, at, ring(rng.uniform(2560, 3100)), 0.081)
    for x in sound("harbor", 5.73, 0.83):
        t = time(5.66)
        place(
            x,
            0,
            (air(t, 65, 490) + 0.38 * air(t, 480, 3900))
            * (0.67 + 0.29 * tone(0.42 * t) + 0.12 * tone(0.94 * t))
            * taper(t, 0.85, 1.42),
            0.58,
        )
        for at in [1.45, 1.78]:
            t = time(0.59)
            phase = 919 * t + 31 * tone(0.93 * t - 0.28)
            place(
                x,
                at,
                (tone(phase) + 0.35 * tone(phase * 2)) * taper(t, 0.09, 0.42),
                0.14,
            )
        for _ in range(82):
            at = rng.uniform(0.52, 4.8)
            f = rng.uniform(390, 1470)
            t = time(0.057)
            place(x, at, tone(f * t * (1 + 3 * t)) * np.exp(-88 * t), 0.2)


if __name__ == "__main__":
    controls()
    combat()
    settlement()
