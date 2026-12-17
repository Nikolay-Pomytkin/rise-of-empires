"""Five-tile cities in every era. One tile grid, the camera looks north-east."""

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
            x,
            y,
            z,
            a,
            b,
            h,
            max(1, round(a / 0.462)),
            max(1, round(b / 0.48)),
            frame,
            "chalk",
            "paper",
            door=i == 0,
        )
        z += h + 0.029
        if i < storeys - 1:
            p.block(x, y, z - 0.05, a + 0.237, b + 0.21, 0.075, "beam")
            p.block(x, y, z + 0.009, a + 0.235, b + 0.215, 0.025, "wood")
            p.rail(
                x - a / 2 - 0.109,
                y - b / 2 - 0.096,
                z + 0.024,
                a + 0.22,
                0,
                4,
                0.143,
                frame,
            )
            p.rail(
                x - a / 2 - 0.109,
                y - b / 2 - 0.096,
                z + 0.024,
                0,
                b + 0.19,
                4,
                0.143,
                frame,
            )
    span, depth = (b, a) if turn else (a, b)
    p.roof(
        x,
        y,
        z + 0.022,
        span + 0.385,
        depth + 0.36,
        0.348 + 0.042 * storeys,
        tile,
        turn=turn,
        trim="team",
    )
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
    z = (0.176, 0.282)[level]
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


def _forecourt(p, level, culture, era):
    """Meet the two streets at grade. The south gateway grows around the same lane."""
    river = culture == "asian" and era == "medieval"
    late = era in ("industrial", "modern")
    stone = "chalk" if culture == "mediterranean" or late else "stone"
    inset = "jade" if culture == "asian" else "lead" if late else "red" if culture == "mediterranean" else "roof"

    # A distinction between the broad ceremonial entrance and a smaller side
    # street. Keep the centre open, even when the last corner house goes up.
    for i in range(-3, 4):
        p.block(i * 0.222, -2.408, 0.006, 0.216, 0.165, 0.036, stone)
    cross = -0.308 if river else -0.578
    for i in range(-1, 2):
        p.block(-2.397, cross + i * 0.184, 0.006, 0.196, 0.179, 0.038, stone)
    for sign in (-1, 1):
        # Bronze sockets for the standards, inlaid runners, then the two
        # shallow returns of the terrace. No continuous wall across a road.
        x, y = (0.771, -1.683) if river else (0.813, -1.969)
        p.block(sign * x, y, 0.012, 0.228, 0.228, 0.084, "cobble")
        p.block(sign * x, y, 0.096, 0.194, 0.194, 0.038, stone)
        p.post(sign * x, y, 0.133, 0.071, 0.067, "bronze")
        p.block(sign * 0.677, -1.739, 0.033, 0.094, 1.17, 0.008, stone)
        p.block(sign * 0.677, -1.739, 0.041, 0.048, 1.17, 0.004, inset)
        for i in range(2 + level):
            p.block(sign * (0.961 + 0.361 * i), -2.416, 0.009, 0.354, 0.14, 0.059, "cobble")
            p.block(sign * (0.961 + 0.361 * i), -2.416, 0.068, 0.354, 0.159, 0.029, stone)

    # Low garden walls and paired evergreen urns frame the steps. Draw these
    # after the last house so an extra bush cannot reseed the neighbourhood.
    for sign in (-1, 1):
        x, y = sign * 0.921, -2.302
        p.block(x, y, 0.01, 0.297, 0.305, 0.135, stone)
        p.block(x, y, 0.145, 0.263, 0.268, 0.047, inset)
        p.block(x, y, 0.192, 0.298, 0.301, 0.044, stone)
        p.rod((x, y, 0.235), (x, y, 0.341), 0.084, "bronze" if late else "ochre", 0.143)
        p.post(x, y, 0.341, 0.033, 0.153, "bronze" if late else "pine")
        for i in range(13):
            a = i * 2.4
            r = 0.038 * i**0.5
            tip = (x + r * cos(a), y + r * sin(a), 0.554 + 0.064 * level - r * 1.1)
            p.rod((x, y, 0.37), tip, 0.059, "grass", 0.024)
        if level:
            p.rail(sign * 1.091, -2.416, 0.097, sign * (0.45 + 0.32 * level), 0, 3 + level, 0.144, stone)

    # Three lozenges across the main avenue, like a civic seal in mosaic.
    for i in range(-1, 2):
        w = 0.353 if i == 0 else 0.174
        for j, mat in enumerate((stone, inset, "gilt" if late else stone)):
            side = w * (1 - j * 0.34)
            p.block(i * 0.434, -1.898, 0.033 + j * 0.006, side, side, 0.006, mat, pi / 4)


def river_city(level):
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
    neighbourhood(p, 1.595, -1.276, 1.007, 0.925, 1 + level)
    neighbourhood(p, -1.705, -1.03, 0.972, 0.731, 1)
    shop(p, -1.57, -1.771, False)
    for sign in (-1, 1):
        p.flag(
            0.771 * sign,
            -1.683,
            0.018,
            1.482 + 0.227 * level,
            0.446,
            pi if sign < 0 else 0,
        )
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
        neighbourhood(
            p,
            1.674,
            0.632,
            0.972,
            0.867,
            level + 1,
            turn=True,
            tile="jade",
            frame="red",
        )
        shop(p, 1.521, -2.056, True)
        for sign in (-1, 1):
            p.tree(sign * 2.081, -0.355, 0.819, sign < 0)
    _forecourt(p, level, "asian", "medieval")
    p.finish()


def _roundhouse(p, x, y, r):
    """Limewashed wattle under a thick, bound reed cap."""
    cylinder(r, 0.61, (x, y, 0.335), p.mat["canvas"], verts=16)
    for i in range(12):
        a = i * pi / 6
        p.post(x + r * cos(a), y + r * sin(a), 0.03, 0.63, 0.03, "beam")
    p.block(x, y - r, 0.04, 0.231, 0.054, 0.489, "dark")
    for i in range(4):
        radius = (r + 0.109) * (1 - i * 0.215)
        cylinder(
            radius,
            0.141,
            (x, y, 0.703 + 0.12 * i),
            p.mat["straw"],
            verts=16,
            radius_top=radius * 0.76,
        )
    ring(r * 0.395, 0.023, (x, y, 1.11), p.mat["team"], segments=16)
    p.post(x, y, 1.125, 0.094, r * 0.234, "pine")


def _terrace(p, x, y, w, d, floors, era):
    """A shophouse, warehouse or apartment block, in the local building style."""
    if era == "ancient" and p.north:
        _roundhouse(p, x, y, min(w, d) * 0.49)
        return
    modern, steam = era == "modern", era == "industrial"
    h = 0.463 if steam or modern else 0.655
    p.terrace(x, y, 0.027, w + 0.104, d + 0.104, 0.108)
    z = 0.135
    # Brick warehouses and limestone shops continue into the glass city,
    # where the rear offices have curtain walls.
    if steam or (modern and (y < 0 or (x < 0 and y < 1))):
        light = modern or (x > 0 and y < 1)
        wall = "ivory" if light else "brick"
        trim = "slate" if light else "chalk"
        for i in range(floors):
            p.block(x, y, z, w, d, h, wall)
            for j in range(3):
                a = x + w * (j - 1) * 0.313
                b = y + d * (j - 1) * 0.313
                pane = "glass" if (i + j) % 3 else "lead"
                p.block(a, y - d / 2 - 0.012, z + 0.078, w * 0.181, 0.033, h * 0.656, pane)
                p.block(x - w / 2 - 0.012, b, z + 0.078, 0.033, d * 0.181, h * 0.656, pane)
                for v in (0.05, 0.38):
                    p.block(a, y - d / 2 - 0.023, z + v, w * 0.231, 0.065, 0.038, trim)
                    p.block(x - w / 2 - 0.023, b, z + v, 0.065, d * 0.231, 0.038, trim)
            if i == 0:
                p.block(x, y - d / 2 - 0.06, z, w * 0.219, 0.04, 0.349, "ink")
                p.block(x, y - d / 2 - 0.126, z + 0.358, w * 0.604, 0.243, 0.058, "team")
            z += h
        p.block(x, y, z, w + 0.087, d + 0.087, 0.067, "team")
        p.block(x, y, z + 0.067, w + 0.117, d + 0.117, 0.067, "chalk")
        z += 0.134
        if steam and (x < 0 or y < 0):
            p.cover(x, y, z, w + 0.157, d + 0.143, 0.288, hip=True)
            p.block(x + w * 0.28, y, z + 0.139, 0.117, 0.151, 0.359, "brick")
            p.block(x + w * 0.28, y, z + 0.489, 0.152, 0.185, 0.045, "chalk")
        else:
            p.block(x, y, z, w - 0.066, d - 0.058, 0.026, "slate")
            p.block(x + w * 0.212, y + d * 0.161, z + 0.026, 0.241, 0.233, 0.111, "stone")
            for a in (-0.229, -0.067):
                p.post(x + a, y - 0.092, z + 0.016, 0.146, 0.061, "lead")
        return
    if modern:
        # Alternating narrow white piers and blue-grey windows, with a
        # short canopy over the shop entrance.
        from quarter_late import Lot as Downtown

        Downtown.glass(p, x, y, z, w, d, floors * h, 4, floors)
        for i in range(3):
            p.block(
                x + (i - 1) * w * 0.48,
                y - d / 2 - 0.029,
                z,
                0.043,
                0.076,
                floors * h,
                "chalk",
            )
        p.block(x, y - d / 2 - 0.115, z + 0.364, w * 0.81, 0.289, 0.049, "team")
        z += floors * h
        p.block(x, y, z, w + 0.096, d + 0.096, 0.076, "team")
        p.block(x + 0.039, y + 0.044, z + 0.076, w * 0.62, d * 0.59, 0.174, "chalk")
        p.block(x + 0.039, y + 0.044, z + 0.25, w * 0.68, d * 0.65, 0.033, "ink")
        return
    for i in range(floors):
        p.house(x, y, z, w, d, h, 2 if w < 1.12 else 3, i == 0)
        z += h
        p.block(x, y, z, w + 0.069, d + 0.066, 0.041, "team" if i == floors - 1 else "dress")
        z += 0.041
    p.cover(x, y, z, w + 0.192, d + 0.189, 0.407 if p.north else 0.26)
    if p.north and floors > 1:
        p.block(x + w * 0.28, y, z + 0.135, 0.154, 0.178, 0.48, "brick")
        p.block(x + w * 0.28, y, z + 0.61, 0.199, 0.213, 0.067, "dress")


def _square(p, era):
    """Preserve the public square and both approach streets as the city grows."""
    p.path(0, -1.256, 1.516, 2.356, 7, 11)
    p.path(0, -0.578, 4.676, 0.545, 22, 3, z=0.017)
    p.path(-1.597, -1.574, 1.64, 1.554, 8, 7)
    if era in ("industrial", "modern"):
        # A public fountain on the site of the well.
        for r, z, h, mat in (
            (0.405, 0.038, 0.089, "stone"),
            (0.362, 0.127, 0.059, "aqua"),
            (0.09, 0.175, 0.41, "chalk"),
            (0.216, 0.585, 0.076, "copper"),
        ):
            p.post(0, -0.898, z, h, r, mat)
        ring(0.364, 0.043, (0, -0.898, 0.186), p.mat["chalk"], segments=20)
        sphere(0.099, (0, -0.898, 0.729), p.mat["gilt"])
    else:
        well(p, 0, -0.898)


def major(culture, era):
    """A regional skyline around the same five-tile square as the smaller cities."""
    import bpy
    import building_finish
    import city_asian
    import city_european
    import city_mediterranean
    from quarter_medieval import Yard

    districts = {
        "european": city_european,
        "mediterranean": city_mediterranean,
        "asian": city_asian,
    }
    p = Yard(culture, 312, 2.5)
    _square(p, era)
    districts[culture].build(p, modern=era == "modern")
    for sign in (-1, 1):
        p.flag(0.813 * sign, -1.969, 0.025, 1.67, 0.426, pi if sign < 0 else 0)
    _forecourt(p, 2, culture, era)
    p.finish(era=era)
    building_finish.finish(bpy.context.scene)


def build(hall_builder, suffix, level):
    """Keep streets, market and central landmark in place as density grows."""
    import bpy
    from quarter_medieval import Yard

    if suffix == "_asian":
        river_city(level)
        return

    # Reuse the complete regional civic landmark, including its forecourt.
    # Scale the roots only, leaving parented decoration in local coordinates.
    hall_builder()
    scale = (0.556, 0.602)[level]
    for obj in bpy.context.scene.objects:
        if obj.type in ("MESH", "EMPTY", "CURVE") and obj.parent is None:
            obj.scale *= scale
            obj.location *= scale
            obj.location.y += 1.053
            obj.location.z += 0.024

    era = suffix.split("_")[-1]
    culture = "asian" if "_asian" in suffix else "mediterranean" if "_mediterranean" in suffix else "european"
    p = Yard(culture, 312, 2.5)
    if era == "modern":
        p.mat.update(
            deep=p.mat["lead"],
            curtain=p.mat["glass"],
            sky=p.mat["aqua"],
            zinc=p.mat["stone"],
        )
    _square(p, era)
    mature = era in ("industrial", "modern")
    _terrace(p, -1.839, 0.371, 0.872, 1.073, 2 + level if mature else 1 + level, era)
    _terrace(p, 1.719, -1.326, 1.087, 0.794, 1 + level, era)
    shop(p, -1.536, -1.363, False)
    if level:
        _terrace(p, 1.861, 0.482, 0.842, 1.186, 2, era)
        _terrace(p, -1.855, 1.788, 0.846, 0.905, 2, era)
        _terrace(p, 1.858, 1.834, 0.847, 0.817, 1, era)
        shop(p, 1.661, -2.063, True)
    else:
        for sign in (-1, 1):
            p.tree(1.824 * sign, 1.729, 1.199, sign < 0)
        p.rail(1.304, 0.006, 0.031, 0.969, 0, 5, 0.223, "wood")
        p.tree(1.895, 0.527, 0.954)
    for sign in (-1, 1):
        p.flag(
            0.813 * sign,
            -1.969,
            0.025,
            1.31 + 0.18 * level,
            0.426,
            pi if sign < 0 else 0,
        )
        p.tree(2.19 * sign, -0.569, 0.801, sign == 1)
    p.tree(-1.991, -2.05, 0.772)
    _forecourt(p, level, culture, era)
    p.finish()
