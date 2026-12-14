"""An expanding walled quarter. One tile grid, the camera looks north-east."""

from math import cos, pi, sin

from kit import cylinder, ring, sphere
from medieval_asian import Lot


def neighbourhood(p, x, y, w, d, storeys, *, turn=False, tile="roof", frame="pine"):
    """Low plaster shopfronts. Upper storeys overhang the shop on brackets."""
    p.terrace(x, y, 0.018, w + 0.09, d + 0.09, 0.122)
    z = 0.14
    for i in range(storeys):
        h = 0.614 if i else 0.696
        a, b = w + i * 0.046, d + i * 0.04
        p.hall(
            x, y, z, a, b, h, max(1, round(a / 0.462)), max(1, round(b / 0.48)), frame, "chalk", "paper", door=i == 0
        )
        z += h + 0.029
        if i < storeys - 1:
            p.block(x, y, z - 0.05, a + 0.237, b + 0.21, 0.075, "beam")
            p.block(x, y, z + 0.009, a + 0.235, b + 0.215, 0.025, "wood")
            p.rail(x - a / 2 - 0.109, y - b / 2 - 0.096, z + 0.024, a + 0.22, 0, 4, 0.143, frame)
            p.rail(x - a / 2 - 0.109, y - b / 2 - 0.096, z + 0.024, 0, b + 0.19, 4, 0.143, frame)
    span, depth = (b, a) if turn else (a, b)
    p.roof(x, y, z + 0.022, span + 0.385, depth + 0.36, 0.348 + 0.042 * storeys, tile, turn=turn, trim="team")
    p.lantern(x - w * 0.386, y - d * 0.5 - 0.1, 0.806, 0.78)
    if storeys > 1:
        p.lantern(x - w * 0.5 - 0.114, y + d * 0.29, z - 0.06, 0.91)


def well(p, x, y):
    """The original stone well and winch stay as the streets fill in."""
    for i in range(12):
        a = i * pi / 6
        for j in range(2):
            b = a + j * pi / 12
            p.block(
                x + 0.296 * cos(b),
                y + 0.296 * sin(b),
                0.047 + 0.105 * j,
                0.094,
                0.151,
                0.101,
                "stone" if (i + j) % 3 else "chalk",
                b,
            )
    cylinder(0.257, 0.055, (x, y, 0.121), p.mat["bronze"], verts=18)
    ring(0.294, 0.039, (x, y, 0.257), p.mat["chalk"], segments=12)
    for s in (-1, 1):
        p.post(x + s * 0.336, y, 0.18, 0.495, 0.028, "beam")
        p.post(x + s * 0.336, y, 0.597, 0.038, 0.042, "gilt")
    p.rod((x - 0.423, y, 0.622), (x + 0.414, y, 0.622), 0.032, "wood")
    p.rod((x - 0.104, y, 0.622), (x + 0.082, y, 0.622), 0.051, "straw")
    p.post(x, y, 0.147, 0.487, 0.008, "pine")
    p.rod((x - 0.421, y, 0.622), (x - 0.421, y - 0.084, 0.522), 0.016, "bronze")


def shop(p, x, y, sign):
    """Folding canopy over a tray of persimmons and covered jars."""
    for s in (-1, 1):
        p.post(x + s * 0.438, y - 0.171, 0.04, 0.686, 0.018, "pine")
        p.post(x + s * 0.438, y + 0.166, 0.04, 0.817, 0.018, "pine")
    for j in range(7):
        a = x + (j - 3) * 0.141
        mat = "team" if j % 2 == 0 else "canvas"
        p.mesh.box((a, y, 0.787), (0.142, 0.513, 0.022), p.mat[mat], (0.347, 0, 0))
        p.block(a, y - 0.24, 0.623, 0.141, 0.026, 0.086, mat)
    p.block(x, y, 0.04, 0.853, 0.327, 0.208, "pine")
    p.block(x, y, 0.242, 0.948, 0.363, 0.044, "wood")
    for i in range(4):
        for j in range(3):
            sphere(
                0.049,
                (x - 0.322 + 0.1 * i, y - 0.106 + 0.102 * j, 0.328),
                p.mat["cinnabar" if sign else "ochre"],
                subdiv=1,
            )
    for u in (0.12, 0.296):
        sphere(0.084, (x + u, y, 0.353), p.mat["bronze"], scale=(1, 1, 1.139))
        p.post(x + u, y, 0.428, 0.024, 0.06, "straw")


def hall(p, level):
    """The magistrate's hall grows up around the same central entrance."""
    y = 1.491
    z = (0.176, 0.282, 0.399)[level]
    p.terrace(0, y, 0.016, 2.18, 1.321, z - 0.016)
    p.steps(0, 0.817, z, 0.874, 2 + level)
    p.hall(0, y, z, 1.884, 0.985, 0.852, 5, 2)
    p.roof(0, y, z + 0.887, 2.469, 1.546, 0.464, "ochre", trim="team")
    for s in (-1, 1):
        p.lantern(0.686 * s, 0.848, z + 0.813)
        p.rail(0.49 * s, 0.841, z, 0.531 * s, 0, 3, 0.17, "chalk")
    if level:
        z += 1.166
        p.hall(0, y, z, 1.44, 0.793, 0.682, 3, 2, door=False)
        p.roof(0, y, z + 0.695, 2.042, 1.319, 0.519, "ochre", trim="team")
        p.block(0, 1.044, z + 0.337, 0.421, 0.033, 0.178, "ink")
        for x in (-0.132, 0, 0.132):
            p.block(x, 1.02, z + 0.39, 0.075, 0.034, 0.075, "gilt", pi / 4)
    if level == 2:
        z += 1.022
        p.hall(0, y, z, 0.997, 0.694, 0.652, 3, 1, "red", "jade", door=False)
        p.roof(0, y, z + 0.693, 1.702, 1.158, 0.496, "ochre", trim="team")
        for s in (-1, 1):
            p.post(s * 0.29, y, z + 1.154, 0.201, 0.026, "gilt")


def city(level):
    """A five-tile lot. Hold two lanes and the public square open at all tiers."""
    p = Lot(312, 2.5)
    p.path(0, -0.793, 1.487, 3.323, 6, 14)
    p.path(-1.558, -0.308, 1.632, 0.651, 7, 3)
    p.path(1.526, -0.308, 1.576, 0.651, 7, 3)
    if level:
        p.path(-1.66, -1.605, 1.465, 1.628, 6, 7)
        p.path(1.607, -1.605, 1.579, 1.628, 7, 7)
    hall(p, level)
    well(p, 0.088, -0.504)
    neighbourhood(p, -1.618, 0.611, 0.964, 0.979, 1 + level, turn=True, frame="red")
    neighbourhood(p, 1.595, -1.276, 1.007, 0.925, 1 + int(level > 0), turn=False)
    neighbourhood(p, -1.705, -1.03, 0.972, 0.731, 1 + int(level == 2))
    shop(p, -1.57, -1.771, False)
    for sign in (-1, 1):
        p.flag(0.771 * sign, -1.683, 0.018, 1.482 + 0.227 * level, 0.446, pi if sign < 0 else 0)
        p.tree(sign * 2.083, -2.171, 0.748 + 0.108 * level, sign == 1)
        if level:
            neighbourhood(p, sign * 1.811, 1.784, 0.682, 0.753, level, turn=True)
        else:
            p.tree(sign * 1.714, 1.774, 1.228, sign < 0)
    if level == 0:
        p.tree(1.593, 0.836, 1.184)
        p.rail(1.007, 0.118, 0.031, 1.168, 0, 5, 0.242, "wood")
        p.rail(2.175, 0.118, 0.031, 0, 1.011, 5, 0.242, "wood")
        for i in range(3):
            p.block(1.978, -0.39 + i * 0.166, 0.045, 0.279, 0.134, 0.147, "straw")
    else:
        neighbourhood(p, 1.674, 0.632, 0.972, 0.867, level + 1, turn=True, tile="jade", frame="red")
        shop(p, 1.521, -2.056, True)
        for sign in (-1, 1):
            p.tree(sign * 2.081, -0.355, 0.819, sign < 0)
    if level == 2:
        # A roofed processional gateway straddles the south lane, with an
        # unobstructed arch framing the original street.
        for sign in (-1, 1):
            for y in (-2.237, -1.926):
                p.post(sign * 0.539, y, 0.023, 0.957, 0.064, "red")
                p.post(sign * 0.539, y, 0.025, 0.173, 0.093, "stone")
            p.lantern(0.524 * sign, -2.385, 0.988, 0.862)
        p.block(0, -2.079, 0.914, 1.384, 0.421, 0.092, "team")
        p.block(0, -2.079, 1.003, 1.428, 0.442, 0.061, "red")
        p.roof(0, -2.042, 1.063, 1.653, 0.85, 0.346, "jade")
    p.finish()
