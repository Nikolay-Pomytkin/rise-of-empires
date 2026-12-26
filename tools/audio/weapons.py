"""Render the weapons each age adds, and more takes of the ones heard most.

python3 tools/audio/weapons.py [name ...]
"""

import numpy as np
from acoustics import (
    RATE, TAU, between, blank, bubbles, click, far, grit, hump, main, metal, modes, noise,
    outdoors, place, pulse, rise, rng, rub, sound, stone, thump, time, wander, wood,
)


@sound("attack_order", -11.0, squash=3.0)
def latch():
    """A thumb releases a latch. The tongue scrapes back and seats hard."""
    x = blank(0.245)
    # A quick response to the hand before the catch.
    place(x, 0, wood(665, 0.55, 0.064), 0.32)
    place(x, 0, click(1400, 5200, 0.014), 0.22)
    # Tension rises on the slide. Three shallow teeth go by.
    slide = rub(0.061, np.linspace(76, 144, len(time(0.061))),
                [(762, 230, 0.55), (1640, 415, 1), (2940, 690, 0.63)])
    place(x, 0.001, slide * hump(0.061, 0.03, 0.021), 0.48)
    for at, level in ((0.009, 0.11), (0.020, 0.14), (0.028, 0.19)):
        place(x, at, click(1300, 4600, 0.015), level)
    # One brisk clack, body first and a small steel tongue ringing above it.
    place(x, 0.038, wood(357, 0.65, 0.102), 0.74)
    place(x, 0.038, thump(207, 0.091, 0.17), 0.63)
    place(x, 0.039, click(1450, 6200, 0.028), 0.37)
    place(x, 0.041, metal(1225, 0.152, 0.61, (1, 1.68, 2.73, 4.32)), 0.56)
    place(x, 0.047, metal(1825, 0.071, 0.53), 0.18)
    return x


def stone_strike(low, face, split, chips):
    """The block hits at an angle, breaks up and scatters across the ground."""
    x = blank(0.94)
    place(x, 0, stone(face, 0.85), 0.82)
    place(x, 0.001, click(510, 5100, 0.050), 0.48)
    place(x, 0.002, thump(low, 0.49, 0.78), 1.25)
    place(x, 0.003, noise(0.38, 78, 400) * pulse(0.38, 0.006, 0.37), 0.84)
    # The crack runs through the block and one large piece strikes again.
    for at, pitch, size in ((0.009, 1.41, 0.54), (0.017, 2.34, 0.46),
                            (split, 0.84, 0.73), (split + .012, 2.66, 0.38)):
        place(x, at, stone(face * pitch, 0.64), size)
    place(x, split, thump(1.67 * low, 0.28, 0.5), 0.71)
    place(x, split, noise(0.3, 165, 1140) * pulse(0.30, 0.004, 0.23), 0.39)
    # Dust falls away quickly. Loose grit follows a few larger bouncing chips.
    place(x, 0.032, noise(0.44, 290, 3150) * hump(0.44, 0.076, 0.099), 0.076)
    place(x, 0.049, grit(0.49, chips, 525, 2950, early=1.94), 0.27)
    for at, pitch, size, gap in (
        (split + 0.059, face * 1.1, 0.47, 0.104),
        (split + 0.115, face * 1.9, 0.31, 0.084),
        (split + 0.238, face * 2.75, 0.21, 0.117),
    ):
        fragment = stone(pitch, between(0.41, 0.74))
        for _ in range(4):
            place(x, at, fragment, size)
            at += gap
            gap *= 0.61
            size *= 0.48
    return outdoors(x, echoes=0.17, spread=0.165, tail=0.40, dark=2300)


@sound("stone_hit", -9.0, squash=4.0)
def broad_face():
    return stone_strike(77, 313, 0.052, 41)


@sound("stone_hit_2", -9.0, squash=4.0)
def corner():
    return stone_strike(86, 373, 0.078, 38)


def swish(seconds, at, width, low, high):
    """A blade or a shaft through the air."""
    return noise(seconds, low, high) * hump(seconds, at, width)


# Antiquity: bronze and ash on a hide-covered shield. A knock with a little
# bronze in it, where the steel of later ages rings.
def spear(shield, bronze, second=None):
    x = blank(0.52)
    place(x, 0, swish(0.12, 0.05, 0.03, 500, 2600), 0.13)
    for at, level in [(0.045, 1), (second, 0.62)] if second else [(0.045, 1)]:
        place(x, at, wood(shield * between(0.97, 1.03), 0.9, 0.17), 0.95 * level)
        place(x, at, thump(shield * 0.55, 0.14), 0.6 * level)
        place(x, at + 0.002, metal(bronze, 0.24, 0.8, (1, 1.52, 2.44, 3.31)), 0.17 * level)
        place(x, at + 0.006, noise(0.09, 700, 3200) * pulse(0.09, 0.004, 0.07), 0.16 * level)
    return outdoors(x, 0.1, tail=0.25)


@sound("spear")
def spear_1():
    return spear(236, 905)


@sound("spear_2")
def spear_2():
    return spear(205, 1010, 0.21)


@sound("spear_3")
def spear_3():
    return spear(262, 838, 0.16)


# Two more parries for `clash`, whose first take is in effects.py.
def parry(pitches, seconds, slide):
    x = blank(seconds)
    for at, pitch, level in pitches:
        place(x, at, metal(pitch, 0.42, 0.95), 0.62 * level)
        place(x, at + 0.001, metal(pitch * 1.335, 0.3, 0.95), 0.4 * level)
        place(x, at, click(1800, 10500, 0.03), 0.62 * level)
        place(x, at, wood(320, 0.8, 0.07), 0.4 * level)
    t = time(slide)
    place(x, pitches[0][0] + 0.03, noise(slide, 2600, 8200) * np.sin(np.pi * t / slide) ** 2, 0.1)
    return outdoors(x, 0.12, tail=0.35)


@sound("clash_2")
def clash_2():
    return parry([(0, 1180, 1), (0.13, 925, 0.55)], 0.62, 0.16)


@sound("clash_3")
def clash_3():
    return parry([(0, 985, 1)], 0.6, 0.3)


# The bayonet ages: rifle stocks and short steel, with next to no ring.
def bayonet(stock, second):
    x = blank(0.42)
    place(x, 0, swish(0.1, 0.045, 0.026, 700, 3000), 0.12)
    place(x, 0.04, wood(stock, 1.15, 0.085))
    place(x, 0.043, metal(1890, 0.085, 1), 0.3)
    place(x, second, thump(118, 0.12), 0.75)
    place(x, second, noise(0.07, 350, 2100) * pulse(0.07, 0.003, 0.06), 0.33)
    place(x, second + 0.012, wood(stock * 0.72, 0.5, 0.06), 0.32)
    return outdoors(x, 0.09, tail=0.22)


@sound("bayonet")
def bayonet_1():
    return bayonet(515, 0.13)


@sound("bayonet_2")
def bayonet_2():
    return bayonet(442, 0.165)


# A sling: the pouch cracks open and the stone hums away.
def sling(hum):
    x = blank(0.4)
    place(x, 0, click(1100, 6200, 0.022), 0.95)
    place(x, 0, thump(190, 0.06), 0.4)
    t = time(0.3)
    pitch = hum * (1 - 0.42 * t / 0.3)
    flight = np.sin(TAU * np.cumsum(pitch) / RATE + 1.1 * np.sin(TAU * 41 * t))
    flight += 1.3 * noise(0.3, 420, 1900)
    place(x, 0.012, flight * rise(t, 0.012) * np.exp(-9.5 * t) * rise(t[::-1], 0.12), 0.26)
    # The thong still swinging.
    place(x, 0.13, swish(0.24, 0.1, 0.05, 260, 950), 0.16)
    return outdoors(x, 0.07, tail=0.22)


@sound("sling")
def sling_1():
    return sling(610)


@sound("sling_2")
def sling_2():
    return sling(535)


# Two more bows. The string stops dead, the shaft whispers off.
def bow(string, away):
    x = blank(0.5)
    t = time(0.17)
    twang = sum(np.sin(TAU * string * h * t + h) / h**0.8 * np.exp(-(17 + 9 * h) * t) for h in range(1, 9))
    place(x, 0, twang * rise(t, 0.0012), 0.62)
    place(x, 0, wood(310, 0.6, 0.06), 0.55)
    place(x, 0.003, click(1500, 7000, 0.013), 0.45)
    t = time(away)
    shaft = noise(away, 1500, 7800) * np.exp(-((t - 0.05) / 0.035) ** 2) + 0.7 * noise(away, 700, 3000) * hump(
        away, 0.1, 0.06
    )
    place(x, 0.015, shaft, 0.27)
    return outdoors(x, 0.07, tail=0.25)


@sound("bow_2")
def bow_2():
    return bow(139, 0.31)


@sound("bow_3")
def bow_3():
    return bow(117, 0.36)


# An arrow or a stone arriving: wood, turf or hide, and the shaft trembling.
def arrival(body, tremble):
    x = blank(0.32)
    place(x, 0, wood(body, 1.2, 0.09))
    place(x, 0, thump(body * 0.5, 0.07), 0.3)
    place(x, 0.003, noise(0.07, 600, 3400) * pulse(0.07, 0.002, 0.055), 0.42)
    t = time(0.2)
    shaft = np.sin(TAU * 214 * t) + 0.6 * np.sin(TAU * 397 * t)
    shaft *= (0.5 + 0.5 * np.sin(TAU * tremble * t)) * np.exp(-21 * t)
    place(x, 0.012, shaft * rise(t, 0.004), 0.13)
    return outdoors(x, 0.06, tail=0.16)


@sound("hit_2", squash=4)
def hit_2():
    return arrival(415, 31)


@sound("hit_3", squash=4)
def hit_3():
    return arrival(318, 26)


# Black powder: one sharp report, its slap off the ground, then the field.
def report(low, crack, slap, tail):
    x = blank(0.34)
    place(x, 0, click(900, 11000, crack, 0.05), 1.0)
    place(x, 0, noise(0.12, 380, 3100) * pulse(0.12, 0.001, 0.1), 0.95)
    place(x, 0.002, thump(low, 0.11, 0.9), 0.62)
    place(x, slap, noise(0.13, 300, 1900) * pulse(0.13, 0.006, 0.12), 0.36)
    return outdoors(x, 0.3, 0.33, tail, 2600)


@sound("shot_2", squash=4)
def shot_2():
    return report(148, 0.021, 0.052, 0.5)


@sound("shot_3", squash=4)
def shot_3():
    return report(172, 0.016, 0.071, 0.55)


# A machine gun: a short burst at eleven rounds a second, no two alike.
def burst(rounds, low):
    x = blank(0.09 * rounds + 0.12)
    at = 0.0
    for i in range(rounds):
        level = between(0.8, 1) * (1 if i else 1.08)
        place(x, at, click(1300, 10500, 0.012, 0.03), 0.85 * level)
        place(x, at, noise(0.065, 360, 2900) * pulse(0.065, 0.0007, 0.058), 0.85 * level)
        place(x, at + 0.001, thump(low * between(0.96, 1.04), 0.06, 0.8), 0.6 * level)
        # The bolt, and brass on the ground.
        place(x, at + 0.034, metal(2350, 0.02, 1), 0.075 * level)
        at += between(0.083, 0.094)
    place(x, at + 0.03, metal(between(3900, 4400), 0.05, 0.8), 0.028)
    return outdoors(x, 0.22, 0.26, 0.42, 2900)


@sound("burst", squash=4)
def burst_1():
    return burst(6, 128)


@sound("burst_2", squash=4)
def burst_2():
    return burst(4, 136)


@sound("burst_3", squash=4)
def burst_3():
    return burst(7, 122)


# A tank's gun: flat and hard, steel ringing after, dust coming down.
@sound("tank", squash=4)
def tank():
    x = blank(1.0)
    place(x, 0, click(700, 12000, 0.03, 0.08), 1.0)
    place(x, 0, noise(0.26, 210, 2300) * pulse(0.26, 0.0008, 0.21), 1.1)
    place(x, 0.002, thump(68, 0.45, 1.4), 0.95)
    place(x, 0.004, modes(214, [1, 1.83, 2.9, 4.42], [0.4, 0.3, 0.2, 0.14], [1, 0.7, 0.5, 0.3], 0.5), 0.2)
    place(x, 0.075, noise(0.6, 60, 420) * pulse(0.6, 0.02, 0.55), 0.42)
    place(x, 0.3, grit(0.5, 22, 1500, 5200), 0.05)
    return outdoors(x, 0.26, 0.42, 0.8, 2000)


# Guns of the last ages: a deeper blow, then the shell tearing away.
@sound("gun", squash=4)
def gun():
    x = blank(1.6)
    place(x, 0, click(500, 9000, 0.045, 0.1), 0.85)
    place(x, 0, noise(0.42, 140, 1500) * pulse(0.42, 0.001, 0.38), 1.15)
    place(x, 0.003, thump(52, 0.65, 1.6), 0.95)
    place(x, 0.11, noise(0.5, 55, 520) * pulse(0.5, 0.03, 0.5), 0.5)
    t = time(1.15)
    rush = noise(1.15, 330, 1500) * (0.7 + 0.3 * wander(1.15, 0.05)) * rise(t, 0.14) * np.exp(-3.6 * t)
    place(x, 0.1, rush, 0.22)
    return outdoors(x, 0.34, 0.5, 1.1, 1500)


# A bullet striking earth or masonry.
def strike(pitch):
    x = blank(0.24)
    place(x, 0, click(900, 8200, 0.016), 0.9)
    place(x, 0, stone(pitch, 0.7), 0.5)
    place(x, 0.001, thump(205, 0.055), 0.6)
    place(x, 0.007, noise(0.11, 1100, 5200) * pulse(0.11, 0.008, 0.1), 0.27)
    place(x, 0.03, grit(0.16, 9, 1400, 4600), 0.22)
    return outdoors(x, 0.07, tail=0.15)


@sound("bullet", squash=4)
def bullet_1():
    return strike(1010)


@sound("bullet_2", squash=4)
def bullet_2():
    return strike(760)


# A heavy shot into water: the slap, the column, and the column falling back.
@sound("splash")
def splash():
    x = blank(1.75)
    place(x, 0, click(300, 5200, 0.05, 0.09), 0.75)
    place(x, 0, thump(82, 0.3, 1.2), 1.0)
    t = time(1.4)
    column = noise(1.4, 300, 2600) * rise(t, 0.09) * np.exp(-5.2 * t)
    falling = noise(1.4, 900, 6800) * np.exp(-(((t - 0.52) / 0.3) ** 2))
    place(x, 0.01, column, 0.62)
    place(x, 0.01, falling, 0.2)
    place(x, 0.2, bubbles(1.4, 420, 320, 2600, [0.5, 1, 0.8, 0.4, 0.15, 0.03]), 0.42)
    return outdoors(x, 0.08, tail=0.3)


# More footfalls and hooves: the same ground, other feet.
def step(heel, grain):
    x = blank(0.3)
    for at, level in [(0, 1), (0.13, 0.72)]:
        place(x, at, noise(0.12, 60, 190) * pulse(0.12, 0.016, 0.11), 0.75 * level)
        place(x, at + 0.014, thump(heel, 0.07), 0.42 * level)
        place(x, at + 0.03, noise(0.11, 240, 1050) * pulse(0.11, 0.012, 0.1), 0.42 * level)
        place(x, at + 0.045, noise(0.1, 1100, 4600) * pulse(0.1, 0.014, 0.09), grain * level)
    return far(x, 25)


@sound("step_2")
def step_2():
    return step(96, 0.15)


@sound("step_3")
def step_3():
    return step(84, 0.21)


@sound("hoof_2")
def hoof_2():
    x = blank(0.5)
    for at, pitch, level in [(0, 171, 1), (0.085, 226, 0.7), (0.19, 149, 0.9), (0.262, 243, 0.55)]:
        place(x, at, wood(pitch, 0.6, 0.07), level)
        place(x, at, thump(pitch * 0.45, 0.075), 0.7 * level)
        place(x, at + 0.012, noise(0.08, 200, 1300) * pulse(0.08, 0.01, 0.07), 0.3 * level)
    return outdoors(x, 0.05, tail=0.14)


# Wheels under a siege engine or a cart: a heavy roll, and dry axles.
@sound("wheels")
def wheels():
    n = 2.1
    t = time(n)
    x = noise(n, 48, 210) * (0.45 + 0.55 * wander(n, 0.16)) * 0.55
    x += noise(n, 350, 1500) * (0.25 + 0.75 * wander(n, 0.11)) ** 2 * 0.13
    for at, low, high, level in [(0.28, 96, 128, 0.5), (1.02, 88, 119, 0.62), (1.55, 104, 91, 0.35)]:
        length = between(0.24, 0.34)
        turn = rub(length, np.linspace(low, high, round(RATE * length)), [(610, 160, 1), (1130, 300, 0.6), (320, 120, 0.6)])
        place(x, at, turn * hump(length, length * 0.5, length * 0.3), level)
    for at in [0.16, 0.63, 0.94, 1.43, 1.77]:
        place(x, at, wood(between(140, 190), 0.4, 0.09), between(0.25, 0.5))
    return far(x * rise(t, 0.35) * rise(t[::-1], 0.45), 30)


# A tank or a lorry going by: a slow heavy diesel, and links on their wheels.
@sound("engine")
def engine():
    n = 2.3
    t = time(n)
    beat = np.cumsum(31 + 2.2 * wander(n, 0.4, -1, 1)) / RATE
    turn = beat - np.floor(beat)
    strength = rng.uniform(0.72, 1, int(beat[-1]) + 2)[np.floor(beat).astype(int)]
    puff = strength * np.exp(-7 * turn)
    x = noise(n, 130, 720) * puff * 1.1
    for h, level in [(1, 0.2), (2, 0.34), (3, 0.3), (4, 0.24), (6, 0.16), (9, 0.08)]:
        x += level * np.sin(TAU * h * beat + 1.7 * h)
    x += noise(n, 700, 2200) * puff * 0.12
    at = 0.03
    while at < n - 0.1:
        place(x, at, metal(between(820, 1080), 0.04, 0.55, (1, 1.62, 2.7)), between(0.06, 0.16))
        at += between(0.055, 0.09)
    return far(x * rise(t, 0.5) * rise(t[::-1], 0.6), 40)


# Oars: a dry creak in the lock, the blades in, the pull, the drip.
@sound("oars")
def oars():
    x = blank(1.9)
    creak = rub(0.36, np.linspace(118, 74, round(RATE * 0.36)), [(520, 130, 1), (980, 260, 0.5), (260, 110, 0.7)])
    place(x, 0, creak * hump(0.36, 0.17, 0.11), 0.36)
    place(x, 0.27, noise(0.8, 260, 2100) * hump(0.8, 0.21, 0.09), 0.5)
    place(x, 0.4, noise(0.9, 180, 1200) * hump(0.9, 0.34, 0.24), 0.38)
    place(x, 0.34, bubbles(1.35, 260, 350, 2800, [1, 0.9, 0.5, 0.35, 0.2, 0.08]), 0.5)
    place(x, 0.98, wood(205, 0.4, 0.08), 0.24)
    return far(outdoors(x, 0.05, tail=0.2), 30)


# A steamer: her engine slow and low, water folding past the bow.
@sound("steamer")
def steamer():
    n = 2.8
    t = time(n)
    x = noise(n, 170, 2300) * (0.35 + 0.4 * wander(n, 0.5)) * 0.34
    x += noise(n, 45, 140) * 0.3
    for at in np.arange(0.12, n - 0.4, 0.47):
        place(x, at, noise(0.26, 60, 330) * pulse(0.26, 0.03, 0.24), 0.72)
        place(x, at + 0.03, thump(52, 0.22), 0.55)
        place(x, at + 0.21, noise(0.16, 300, 1100) * pulse(0.16, 0.03, 0.14), 0.13)
    return far(x * rise(t, 0.6) * rise(t[::-1], 0.7), 45)


if __name__ == "__main__":
    main()
