"""Street-facing market sills and planting. Keep the trading aisle in activity.py clear."""

from math import cos, pi, sin, tau
from random import Random

import kit


def build(p, era, culture):
    # Do not shift the paving or any of the actors. The medieval boards meet
    # the existing cobbles at 0.033, just below the merchants' feet.
    rng = Random(189)
    clay = kit.paint("market fired clay", (0.43, 0.138, 0.067), scale=20)
    cream = kit.paint("market limestone", (0.666, 0.546, 0.379), scale=9)
    foliage = kit.MeshBuilder("Market herbs")
    greens = [
        kit.paint("market leaf " + str(i), rgb, scale=18)
        for i, rgb in enumerate(((0.034, 0.101, 0.042), (0.104, 0.223, 0.055), (0.258, 0.359, 0.066)))
    ]
    flower = kit.paint("market petals", (0.974, 0.832, 0.64) if culture == "asian" else (1, 0.58, 0.054))

    def herb(x, y, z, radius):
        # A dark heart, lighter outer shoots and a few bright flower heads.
        foliage.tube([(x, y, z), (x, y, z + radius)], radius * 0.85, greens[0], radius_end=radius * 0.56)
        for j in range(9):
            a = j * 2.4
            offset = radius * rng.uniform(0.23, 0.8)
            h = radius * rng.uniform(1.18, 1.76) - offset * 0.62
            tip = x + cos(a) * offset, y + sin(a) * offset, z + h
            foliage.tube([(x, y, z), tip], radius * 0.51, rng.choice(greens[1:]), sides=5, radius_end=radius * 0.32)
            if j % 4 == 0:
                foliage.tube([tip, (*tip[:2], tip[2] + radius * 0.29)], radius * 0.21, flower, sides=5)

    def pot(x, y, r, material):
        rings = []
        for height, radius in ((0, 0.65), (1.25, 0.89), (1.31, 1), (1.51, 1)):
            rings.append(
                [
                    (x + r * radius * cos(a * tau / 12), y + r * radius * sin(a * tau / 12), height * r)
                    for a in range(12)
                ]
            )
        p.mesh.loft(rings, p.colour(material))
        p.post(x, y, r * 1.32, r * 0.1, r * 1.02, cream)
        herb(x, y, r * 1.48, r)

    # Distances along the south (-Y) and west (-X) edges, measured from the lot centre.
    def at(west, along, out):
        return (-out, along) if west else (along, -out)

    def course(west, start, end, depth, length, height, material, out=1.46):
        shades = kit.variants(p.colour(material), 0.15)
        count = round((end - start) / length)
        unit = (end - start) / count
        for i in range(count):
            xy = at(west, start + (i + 0.5) * unit, out)
            p.block(*xy, 0, unit - 0.005, depth, height, rng.choice(shades), west * pi / 2)

    def bed(west, start, end, wall, lip, depth=0.21, height=0.155, out=1.445):
        length = end - start
        xy = at(west, (start + end) / 2, out)
        p.block(*xy, 0, length, depth, height - 0.026, wall, west * pi / 2)
        p.block(*xy, height - 0.026, length + 0.025, depth + 0.018, 0.026, lip, west * pi / 2)
        p.block(*xy, height, length - 0.041, depth - 0.044, 0.009, "beam", west * pi / 2)
        count = round(length / depth)
        for i in range(count):
            pos = start + length * (i + 0.5) / count
            herb(*at(west, pos, out), height + 0.004, depth * rng.uniform(0.42, 0.52))

    if era == "ancient":
        if culture == "european":
            # A short boardwalk along the pitches. Stop before the sheep pen.
            course(True, -1.42, -0.3, 0.203, 0.17, 0.026, "wood")
            course(False, -1.346, -0.887, 0.177, 0.14, 0.025, "wood")
            bed(True, -0.92, -0.484, "wood", "pine", height=0.125)
            pot(-1.415, -1.395, 0.128, clay)
        elif culture == "mediterranean":
            # Pale curb flush with the macellum's stone court.
            for west in (True, False):
                course(west, -1.46, 1.46, 0.097, 0.29, 0.031, cream, 1.51)
            pot(-1.42, -1.419, 0.131, clay)
            pot(-1.439, -0.738, 0.104, "glaze")
            pot(-1.441, -0.525, 0.081, clay)
        else:
            # The walled market admits customers through the narrow south gate.
            course(False, -0.43, 0.13, 0.256, 0.142, 0.034, "wood", 1.405)
            course(True, -1.44, 1.42, 0.099, 0.26, 0.085, "stone", 1.516)
            for x in (-0.626, 0.318):
                bed(False, x - 0.108, x + 0.108, "red", "jade", depth=0.103, height=0.17, out=1.51)
    elif era == "medieval":
        # Leave the right half of the south frontage free for both traders.
        deck, trim, tub = {
            "european": (kit.paint("market oak", (0.456, 0.224, 0.084)), "pine", clay),
            "mediterranean": (cream, "aqua", "aqua"),
            "asian": ("wood", "red", "jade"),
        }[culture]
        for west in (False, True):
            course(
                west,
                -1.348 if west else -1.54,
                1.38,
                0.198,
                0.285 if culture == "mediterranean" else 0.172,
                0.034,
                deck,
                1.449,
            )
            p.block(*at(west, -0.08, 1.55), 0, 2.925, 0.027, 0.039, trim, west * pi / 2)
        bed(True, 0.385, 1.265, tub, cream)
        bed(False, -0.765, -0.365, tub, cream, height=0.123)
        pot(-1.418, -1.419, 0.138, tub)
        pot(-1.447, -1.148, 0.086, clay)
    elif era == "industrial":
        # Worn stone at the entrance, brick under the two iron-bound beds.
        course(False, -1.47, 1.405, 0.143, 0.286, 0.031, "cobble", 1.479)
        course(True, -1.405, 1.348, 0.124, 0.128, 0.044, "brick", 1.493)
        bed(True, 0.134, 1.139, "brick", "ink", depth=0.179, height=0.164, out=1.47)
        bed(False, -1.181, -0.857, "brick", "ink", depth=0.17, out=1.455)
    else:
        # Split the retaining strip at the galleria doors and the parking exits.
        course(True, -0.606, 1.401, 0.141, 0.342, 0.035, "cobble", 1.468)
        course(False, -0.429, 1.045, 0.125, 0.366, 0.028, "cobble", 1.456)
        bed(True, -0.334, 0.167, "cobble", "chalk", depth=0.166, height=0.106)
        bed(False, -0.177, 0.675, "cobble", "chalk", depth=0.16, height=0.102)
    foliage.finish()
