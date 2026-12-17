"""Render five movements. Run from any directory with python3 tools/audio/score.py."""

import numpy as np
from instruments import (
    RATE,
    air,
    bell,
    bow,
    drum,
    place,
    pluck,
    rng,
    room,
    save,
    time,
    wind,
)

# D minor. Each bar is a bass and three upper voices. Open fifths leave
# the flute free to move between natural and raised sixths.
CHORDS = {
    "d": (38, 57, 62, 65),
    "s": (38, 57, 62, 64),
    "g": (43, 58, 62, 67),
    "b": (34, 53, 58, 62),
    "f": (41, 57, 60, 65),
    "c": (36, 55, 60, 64),
    "a": (33, 52, 57, 64),
    "e": (40, 55, 60, 64),
    "h": (33, 55, 61, 64),
}
# Each note gives its pitch and duration in eighth notes. A dash is a breath.
PHRASES = {
    "call": "D3 A2 G1 F2 E2 -1 D3 -2 F2 G1 A3 C+2 A4 -4",
    "field": "-2 F2 A2 D+2 C3 A1 G2 F2 E3 G1 E2 C2 D5 -3",
    "wake": "A2 C+1 D+2 -1 F+2 E+3 D+1 C+2 A2 G3 F1 E2 D2 F4 -4",
    "arch": "D2 F1 G1 A2 C+2 D+4 -2 C+2 A3 G1 F2 A2 G5 -3",
    "tide": "-1 D2 F1 A2 G2 F2 E1 D3 C2 D4 A-2 C2 D6 -2",
    "lantern": "F3 E1 D2 A-2 C2 D1 E1 G2 -2 A2 D+2 C+3 A1 G4 -4",
    "spire": "-2 A2 D+2 E+2 F+3 E+1 D+2 A2 C+3 G1 A2 G2 F3 E1 D2 -2",
    "answer": "G2 A1 G1 F3 D1 E2 F2 G2 -2 A2 F1 E1 D4 D3 -5",
    "horizon": "D4 -2 F2 E4 -2 G2 F4 A3 G1 E6 -2",
    "ember": "A-3 D2 -1 F2 E3 C2 -1 G2 F2 D3 A-3 D5 -3",
    "battle": "D3 D1 A-2 D2 F3 E1 C4 D2 A-2 C2 G-2 A-4 -4",
    "signal": "A-2 D2 -2 A-2 C4 G2 F2 E3 F1 D2 C2 D4 -4",
}
PITCH = {"A": 69, "B": 70, "C": 60, "D": 62, "E": 64, "F": 65, "G": 67}
# Alternate the harmony and the lead in four-bar phrases. A full stop
# leaves an instrumental passage. '!' is the most active section.
MOVEMENTS = [
    (
        "hearth",
        78,
        "dsbc dgcd bfcd dgah",
        "call . tide field . arch call! . answer tide! field .",
    ),
    (
        "cloister",
        88,
        "dbfc gdch bfca gcsd",
        "arch . lantern answer . wake field! arch . spire! answer .",
    ),
    (
        "foundry",
        92,
        "dcbf gceh bfcg bcsd",
        "ember horizon . arch . lantern spire! . wake! field answer .",
    ),
    (
        "meridian",
        82,
        "sbec dfcg bfce gcsd",
        "horizon . call tide . lantern horizon! field . arch! tide .",
    ),
    (
        "standards",
        112,
        "ddbc dgah bbfc gcsd",
        "battle! . signal! battle . signal! wake! battle!",
    ),
]


def hz(note):
    return 440 * 2 ** ((note - 69) / 12)


def render(era, name, bpm, changes, score):
    beat = 60 / bpm
    changes = changes.replace(" ", "")
    score = score.split()
    bars = len(score) * 4
    mix = np.zeros((round((bars * 4 * beat + 3) * RATE), 2), dtype="f")
    war = era == 4
    felt = era in (2, 3)
    for bar in range(bars):
        start = bar * 4 * beat
        phrase = score[bar // 4]
        strong = phrase.endswith("!")
        chord = CHORDS[changes[bar % len(changes)]]
        bass = chord[0]
        # A low bow, moving inner strings and air between phrases.
        for n, note in enumerate((bass, chord[1] - 12, chord[2] - 12, chord[3])):
            if n > 0 and bar < 3 and not war:
                continue
            if n == 3 and (phrase == "." or era == 0):
                continue
            level = [0.34, 0.22, 0.21, 0.14][n]
            place(
                mix,
                start + 0.03 * n,
                bow(hz(note), 4 * beat + 0.52),
                level,
                [0, -0.52, 0.41, 0.6][n],
            )

        pattern = (
            (0, 2, 4.5, 6),
            (0, 1, 3, 4, 6, 7),
            (0, 3, 4, 6),
            (0, 2, 3, 5, 6),
            (0, 1, 3, 4, 5, 6, 7),
        )[era]
        if not war:
            if bar % 8 == 7 or (bar // 4) % 5 == 2:
                pattern = pattern[:2]
            elif (bar // 4) % 3 == 1:
                pattern = pattern[::2]
            elif bar % 4 == 2:
                pattern = (0, 1.5, 4, 5.5, 7)
        for i, tick in enumerate(pattern):
            part = (0, 1, 3, 2, 1, 2, 3)[i]
            note = bass + 12 if part == 0 else chord[part]
            width = 0.34 if i % 2 else -0.38
            if war:
                # Staccato low strings, doubled in fifths on accented beats.
                place(
                    mix,
                    start + tick * beat / 2,
                    bow(hz(note - 12), 0.46, True),
                    1.65,
                    width,
                )
                if tick in (0, 4):
                    place(
                        mix, start + tick * beat / 2, bow(hz(bass + 7), 0.6), 1.5, -0.35
                    )
            else:
                place(
                    mix,
                    start + tick * beat / 2 + rng.uniform(0, 0.028),
                    pluck(hz(note), 2.35, felt),
                    rng.uniform(0.17, 0.35),
                    width,
                )
            if strong and not war and tick in (0, 4):
                place(
                    mix,
                    start + tick * beat / 2,
                    pluck(hz(note + 12), 1.6),
                    0.21,
                    -width,
                )

        # The twelve-bar rest pattern gives the everyday music space.
        if (
            war or (bar >= 4 and bar % 12 < 8 and era != 3) or strong
        ) and bar != bars - 1:
            for tick in [0, 3, 4, 6.5] if war else [0, 4.5]:
                place(
                    mix,
                    start + tick * beat / 2,
                    drum(61 if tick == 0 else 98),
                    (1.45 if war else 0.36) * (1 if tick == 0 else 0.65),
                    -0.13,
                )
            for tick in [2, 3.5, 6, 7, 7.5] if war else [3, 6]:
                place(
                    mix,
                    start + tick * beat / 2,
                    drum(132 if war else 184, 1.1),
                    rng.uniform(0.17, 0.28) if war else 0.095,
                    0.47,
                )
        if war and bar % 2 == 0:
            place(mix, start, drum(48, 0.22), 1.37)
            place(mix, start + 0.022, drum(75, 0.11), 0.79, 0.28)
            place(mix, start + 6 * beat / 2, drum(82, 0.14), 0.92, -0.36)
        if bar % 8 == 0 and bar > 0:
            t = time(2.5)
            place(
                mix,
                start - 0.9,
                air(t, 2900, 10500) * np.exp(-3.5 * abs(t - 0.9)),
                0.039,
                0.25,
            )
        if bar % 4 == 0 and (era in (1, 3) or strong):
            place(mix, start + 0.017, bell(hz(chord[2] + 12), 3), 0.13, -0.63)
        if bar % 4 != 0 or phrase == ".":
            continue
        offset = 0
        for token in PHRASES[phrase.rstrip("!")].split():
            key, length = token[:-1], int(token[-1])
            duration = length * beat / 2
            at = start + offset * beat / 2 + rng.uniform(0.006, 0.036)
            offset += length
            if key == "-":
                continue
            note = PITCH[key[0]] + 12 * (key.endswith("+") - key.endswith("-"))
            if war or era == 2:
                lead = bow(hz(note - 12), duration + 0.24, brass=True)
                if war:
                    lead += 0.75 * bow(hz(note), duration + 0.24, brass=True)
            elif era == 3 or (era == 1 and bar % 8 == 0):
                lead = pluck(hz(note), duration + 1.6, felt)
            else:
                lead = wind(hz(note), duration + 0.055)
            place(mix, at, lead, rng.uniform(0.39, 0.49), 0.15)
            if not war and (strong or era in (1, 2, 3)):
                place(
                    mix,
                    at + 0.04,
                    pluck(hz(note - 12 if era == 0 else note), 1.9),
                    0.24,
                    -0.29,
                )
        assert offset == 32, phrase
    save(name, room(mix, 2.6, 0.33), 0.71, 0.139 if war else 0.119, 2.8)


if __name__ == "__main__":
    for i, movement in enumerate(MOVEMENTS):
        rng.bit_generator.state = np.random.default_rng(1841 + i).bit_generator.state
        render(i, *movement)
