"""Loading edges on three-tile lots. Ports are built on land, then turned with the slip."""

from math import pi
from random import Random

import kit


def _sill(p, side, start, end, count, top, material, depth=0.132):
    """Flush cut stones with separate joints, inset on the street side."""
    step = (end - start) / count
    shades = kit.variants(p.colour(material), 0.135)
    for i in range(count):
        u = start + (i + 0.5) * step
        v = 1.498 - depth * 0.5
        x, y = {"west": (-v, u), "south": (u, -v), "north": (u, v)}[side]
        p.block(
            x, y, 0.003, step - 0.007, depth, top - 0.003, shades[(3 * i + 1) % len(shades)], (side == "west") * pi / 2
        )


def _drain(p, x, y, count, spacing, *, west=False):
    """A cast grate over a dark bed, leaving the access lane flush."""
    length = count * spacing
    w, d = (0.137, length) if west else (length, 0.137)
    p.block(x, y, 0.01, w, d, 0.031, "beam")
    for i in range(count):
        t = (i + 0.5) * spacing - length / 2
        p.block(
            x if west else x + t, y + t if west else y, 0.041, spacing * 0.56, 0.134, 0.012, "cobble", west * pi / 2
        )


def dockyard(p, era, culture):
    # Local +X is the sea. The shoreward street runs along -X, with a gap
    # for deliveries between the timber stack and the rigging loft.
    if era in ("industrial", "modern"):
        modern = era == "modern"
        _sill(p, "west", -1.49, 1.49, 8 if modern else 12, 0.038, "cobble")
        _sill(p, "south", -1.36, 1.09, 7 if modern else 11, 0.032, "cobble")
        _sill(p, "north", -1.36, 1.09, 7 if modern else 11, 0.03, "cobble")
        _drain(p, -1.421, -0.677, 10, 0.059, west=True)
        if modern:
            # Pick up the colour of the gantry at the mouth of the loading bay.
            for i in range(7):
                p.block(-1.15 + 0.091 * i, -0.721, 0.015, 0.044, 0.219, 0.005, "ochre", -pi / 5)
            for x in (0.046, 0.866):
                p.block(x, -1.436, 0.032, 0.215, 0.089, 0.062, "ink")
                p.block(x, -1.436, 0.094, 0.156, 0.076, 0.016, "ochre")
        else:
            for i in range(8):
                p.block(0.78, -1.369 + 0.151 * i, 0.009, 0.478, 0.143, 0.022, "pine" if i % 3 else "beam")
        return

    # A timber haul-out apron and a durable sill under the shed. The two
    # parallel sleepers follow the apron down to the head of the pier.
    pale = culture == "mediterranean"
    _sill(p, "west", -0.134, 1.483, 6, 0.078, "chalk" if pale else "cobble")
    _sill(p, "west", -1.464, -0.886, 2, 0.046, "stone")
    _sill(p, "north", -1.361, 0.941, 9, 0.043, "stone" if pale else "pine", 0.082)
    wood = kit.variants(p.mat["wood"], 0.25)
    rng = Random(175)
    for i in range(9):
        x = 0.61 + 0.086 * i
        p.block(x, -1.189, 0.007, 0.081, rng.uniform(0.524, 0.603), 0.022, rng.choice(wood))
    for side in (-1, 1):
        p.block(0.953, -1.189 + side * 0.227, 0.029, 0.777, 0.038, 0.021, "pine")
    for i in range(6):
        p.block(-1.319, -0.804 + i * 0.117, 0.006, 0.339, 0.109, 0.024, rng.choice(wood))
    for y in (-0.88, -0.129, 1.394):
        p.post(-1.427, y, 0.012, 0.216, 0.063, "beam")
        p.post(-1.427, y, 0.167, 0.042, 0.069, "red" if culture == "asian" else "straw")


def oil_well(p, era, culture):
    # Extend the slatted pit floor only where the casks leave the derrick.
    for i in range(7):
        p.block((i - 3) * 0.121, -1.391, 0.01, 0.115, 0.188, 0.031, "wood" if i % 3 else "pine")
    for sign in (-1, 1):
        p.block(0.877 * sign, -1.335, 0.007, 0.869, 0.077, 0.119, "beam")
        for i in range(3):
            x = (0.499 + i * 0.374) * sign
            p.block(x, -1.345, 0.006, 0.091, 0.121, 0.17, "pine")
            p.block(x, -1.345, 0.176, 0.096, 0.125, 0.032, "lead")
    _sill(p, "west", -1.416, 0.327, 6, 0.06, "dress")
    _drain(p, -1.437, 0.828, 14, 0.059, west=True)


def refinery(p, era, culture):
    # The furnace opening faces the water tub. Keep its west path clear.
    _sill(p, "west", -1.498, 1.498, 11, 0.042, "dress", 0.171)
    _sill(p, "south", -1.32, 1.469, 10, 0.043, "dress", 0.168)
    _drain(p, -1.413, -0.011, 9, 0.068, west=True)
    _drain(p, 0.814, -1.416, 14, 0.068)
    # Low copper-lined catch basin around the cooling vat, in three sections.
    for x, y, w, d in ((-1.421, -0.888, 0.119, 0.887), (-0.97, -1.412, 1.019, 0.128), (-0.201, -1.412, 0.466, 0.128)):
        p.block(x, y, 0.042, w, d, 0.121, "frame")
        p.block(x, y, 0.163, w + 0.012, d + 0.012, 0.03, "copper")
