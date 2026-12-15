"""Early construction sites. The finished two-storey scaffold lives in models.py."""

from math import atan2, ceil, hypot
import random

import kit
import models


def _footings(m, h, opening, framed, rng):
    """Broken courses, returning at the corners. The near right bay is the entry."""
    depth = 0.18
    run = h - 0.14  # Outer face, as in models.scaffold.
    stones = kit.variants(m["stone"], 0.23) + [m["dark_stone"], m["cut_stone"], m["rock"]]
    detail = kit.MeshBuilder("footings")
    for side in ("+x", "+y", "-x", "-y"):
        face = kit.Wall(side, run if side[0] == "+" else -run)
        half = run if face.axis == "x" else run - depth
        spans = [(-half, half)] if side != "-y" else [(-half, opening[0]), (opening[1], half)]
        for start, end in spans:
            width = end - start
            # A dark bed between the fieldstones. Take out a passage even
            # in the mortar, so the path leads into the site.
            face.mbox(detail, (start + end) / 2, 0.044, width, 0.09, depth - 0.03, m["rock"], -depth + 0.015)
            for row in range(2):
                count = max(1, ceil(width / 0.35)) + row
                joint = width / count
                cuts = [start] + [start + joint * (k + rng.uniform(-0.18, 0.18)) for k in range(1, count)] + [end]
                for k, (a, b) in enumerate(zip(cuts, cuts[1:])):
                    thick = depth + rng.uniform(-0.014, 0.01)
                    height = 0.117 + rng.uniform(-0.012, 0.012)
                    stone = rng.choice(stones)
                    # Uneven, chipped ends break up the long ruler-straight runs.
                    bottom = row * 0.115
                    ends = [(a + 0.006, -depth), (b - 0.006, -depth),
                            (b - 0.006, thick - depth), (a + 0.006, thick - depth)]
                    top = [
                        (u + rng.uniform(-0.017, 0.017), out + rng.uniform(-0.015, 0.015))
                        for u, out in ends
                    ]
                    # Advance the second course out from the corners. Draw
                    # the same random shape first so earlier stones stay put.
                    if row and min(k, count - k - 1) > count * (0.34 if framed else 0.08):
                        continue
                    detail.hexa([face.pt(u, bottom, out) for u, out in ends]
                                + [face.pt(u, bottom + height, out) for u, out in top], stone)
        # Rubble sits in the narrow strip of spoil along the excavation.
        for _ in range(round(5 * h)):
            u = rng.uniform(-half, half)
            if side == "-y" and opening[0] < u < opening[1]:
                continue
            r = rng.uniform(0.021, 0.064)
            detail.box(face.pt(u, 0.20 * r, rng.uniform(0.052, 0.145)), (1.7 * r, r, r),
                       rng.choice(stones), (0.15, 0.21, rng.uniform(-1.0, 1.0)))
    kit.bevel_edges(detail.finish(), 0.014)


def _lines(m, h, opening):
    """Pale survey cord draped between stakes. Leave the working entrance free."""
    lines = kit.MeshBuilder("setting out")
    cord = kit.tint(m["rope"], 1.65)
    corners = [(opening[0], -h), (-h, -h), (-h, h), (h, h), (h, -h), (opening[1], -h)]
    for x, y in corners:
        lines.box((x, y, 0.205), (0.062, 0.062, 0.41), m["timber"])
        lines.box((x, y, 0.422), (0.063, 0.063, 0.028), m["wood"])
        lines.box((x, y, 0.33), (0.072, 0.072, 0.046), cord)
    for a, b in zip(corners, corners[1:]):
        middle = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, 0.289)
        lines.tube([(*a, 0.33), middle, (*b, 0.33)], 0.012, cord)
    lines.finish()


def _frame(m, h, deck):
    """Raise the lower ledger on the post grid of the full scaffold."""
    frame = kit.MeshBuilder("first lift")
    wood = m["wood"]
    dark = m["timber"]
    for x in (-h, 0, h):
        for y in (-h, 0, h):
            if x == y == 0:
                continue
            top = deck + (0.27 if x == h or y == h else 0.15)
            frame.box((x, y, top / 2), (0.086, 0.086, top), wood)
            frame.box((x, y, top), (0.083, 0.083, 0.011), kit.tint(wood, 1.55))
            for z in (deck - 0.064, deck + 0.055):
                frame.box((x, y, z), (0.098, 0.098, 0.033), m["rope"])

    for side in ("-x", "-y", "+x", "+y"):
        front = side[0] == "-"
        face = kit.Wall(side, -h if front else h)
        face.mbox(frame, 0, deck, 2 * h + 0.13, 0.084, 0.074, dark, 0.022)
        # Sweep long braces up to each corner, keeping the approach clear.
        for sign in (-1, 1):
            if sign == 1 and side == "-y":
                continue
            rise = deck - 0.06
            face.mbox(frame, sign * h / 2, deck - rise / 2, hypot(h, rise), 0.066, 0.04,
                      wood, 0.034, tilt=sign * atan2(rise, h))
        if front:
            for i, material in enumerate(kit.variants(wood, 0.23)[:3]):
                face.mbox(frame, 0, deck + 0.058, 2 * h + 0.19, 0.034, 0.074, material, i * 0.079 - 0.045)
            for u in (-h, 0, h):
                face.mbox(frame, u, deck - 0.04, 0.05, 0.057, 0.30, dark, -0.05)
    kit.bevel_edges(frame.finish(), 0.007)

    # A leaning ladder, set against the outer edge of the stage-left walk.
    ladder = kit.MeshBuilder("access ladder")
    wall = kit.Wall("-x", -h)
    rise, run = deck + 0.24, 0.27
    for u in (-0.47, -0.23):
        ladder.tube([wall.pt(u, 0.0, 0.42), wall.pt(u, rise, 0.42 - run)], 0.023, wood)
    for i in range(1, ceil((deck + 0.05) / 0.145)):
        z = i * 0.145
        wall.mbox(ladder, -0.35, z, 0.278, 0.028, 0.033, kit.tint(wood, 1.45), 0.42 - run * z / rise)
    ladder.finish()


def site(footprint, framed):
    m = models.BM()
    rng = random.Random(59 + footprint)
    h = footprint / 2 - 0.12
    opening = (0.13 * h, 0.13 * h + min(0.39 * h, 0.64))
    models.dirt_patch(footprint / 2, footprint / 2, seed=20 + footprint, mat=kit.tint(m["dirt"], 1.0, warm=0.12))
    _footings(m, h, opening, framed, rng)

    # Keep the short cross-stacked cut lumber and block piles in place
    # between stages, with a smaller stock at a two-tile site.
    if footprint >= 3:
        models._planks(m, -0.34 * h, 0.28 * h, levels=3 if framed else 5, length=min(0.76 * h, 1.22))
        models._stone_blocks(m, 0.40 * h, 0.36 * h)
        sand = kit.sphere(0.22 * h, (-0.18 * h, -0.31 * h, 0.01), m["sack"], scale=(1.24, 1, 0.53))
        kit.lumpy(sand, strength=0.091, size=0.13, seed=footprint)
        models._cart(m, 0.47 * h, -0.12 * h, rot=-1.78, load="stone", seed=footprint)
        models._rope_coil(m, -0.57 * h, -0.30 * h, r=0.12)
        if footprint == 3:
            models._baskets(m, 0.0, 0.60 * h, fill="brick", n=1)
    else:
        models._planks(m, 0.01, 0.26, levels=3, length=0.8)
        models._stone_blocks(m, -0.13, -0.23)

    if footprint >= 4:
        # Stock for the next bays. Once framed, the hoist swings the
        # first of these lintels clear of the timber stack.
        models._planks(m, -0.03 * h, 0.67 * h, levels=3, length=1.13)
        models._barrel(m, 0.52 * h, 0.69 * h, r=0.13, h=0.32)
        models._baskets(m, -0.62 * h, -0.57 * h, fill="rock", n=3)
        if framed:
            models._crane(m, -0.55 * h, 0.63 * h, h=0.27 * footprint, reach=0.83, rot=-1.23)
        else:
            models._cart(m, -0.49 * h, 0.64 * h, rot=-2.8, load="logs")

    models._barrel(m, -h - 0.14, h - 0.26, r=0.12, h=0.29)
    # A few blocks awaiting the mason and his bucket of mortar.
    for dx, dy, z in ((0, 0, 0.067), (0.20, 0.035, 0.067), (0.08, 0.0, 0.20)):
        kit.box((0.18, 0.15, 0.13), (-h + 0.19 + dx, -h - 0.20 + dy, z), m["cut_stone"], rot=(0, 0, dx))
    x, y = h - 0.13, -h - 0.185
    kit.cylinder(0.10, 0.17, (x, y, 0.085), m["wood"], radius_top=0.134)
    kit.cylinder(0.12, 0.008, (x, y, 0.165), m["plaster"])
    kit.ring(0.129, 0.011, (x, y, 0.14), m["iron"])
    if framed:
        _frame(m, h, 0.45 * 0.60 * footprint)
    else:
        _lines(m, h, opening)
