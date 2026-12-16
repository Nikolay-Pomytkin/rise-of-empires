"""Shrines remain regional after the factories and civic offices converge.

All three traditions share a raised forecourt. Carry a vertical nave, a
circular drum and stacked eaves into the later materials and construction.
"""

from math import cos, pi, sin, tau

import kit
from quarter_medieval import Yard


# Aim height and width at the focus plane. The shorter Modern silhouettes
# leave more room for the low court than their Industrial predecessors.
PORTRAIT_FRAMING = {
    "temple_industrial": (1.61, 5.43),
    "temple_mediterranean_industrial": (1.36, 4.94),
    "temple_asian_industrial": (1.73, 5.63),
    "temple_modern": (1.23, 5.1),
    "temple_mediterranean_modern": (1.1, 4.58),
    "temple_asian_modern": (1.48, 5.48),
}


def cathedral(p):
    """Twin open belfries flank a glazed rose in a red brick nave."""
    p.block(0, 0.375, 0.215, 1.66, 1.73, 1.68, "brick")
    p.cover(0, 0.375, 1.89, 1.888, 2.012, 0.735)
    for j in range(5):
        y = -0.194 + 0.313 * j
        p.arch(-0.846, y, 0.513, 0.204, 1.077, True, "glass", "stone", 0.032)
        p.block(-0.892, y + 0.149, 0.219, 0.179, 0.079, 1.566, "wall")
        p.block(-0.899, y + 0.149, 0.219, 0.259, 0.127, 0.224, "stone")
    p.stripe(0, 0.372, 1.705, 1.746, 1.795, 0.095)
    p.arch(0, -0.509, 0.227, 0.68, 0.858, False, "dark", "chalk", 0.101)
    p.arch(0, -0.555, 0.224, 0.532, 0.749, False, "pine", "dress", 0.034)
    for s in (-1, 1):
        x = s * 0.811
        p.block(x, -0.575, 0.218, 0.624, 0.617, 1.996, "brick")
        for i in range(9):
            p.block(x, -0.575, 0.289 + i * 0.222, 0.646, 0.639, 0.032, "stone")
        p.arch(x, -0.89, 0.669, 0.265, 1.034, False, "glass", "ivory", 0.056)
        p.arch(x - 0.319, -0.575, 0.669, 0.265, 1.034, True, "glass", "ivory", 0.056)
        for dx in (-0.278, 0.278):
            p.block(x + dx, -0.891, 0.223, 0.083, 0.126, 1.842, "ivory")
            p.spire(x + dx, -0.891, 2.095, 0.088, 0.493)
        p.stripe(x, -0.575, 1.939, 0.703, 0.693, 0.135)
        p.block(x, -0.575, 2.074, 0.728, 0.73, 0.155, "stone")
        p.bell(x, -0.575, 2.226, 0.731)
    for r, mat, v in ((0.433, "ivory", -0.515), (0.385, "ink", -0.549), (0.318, "glass", -0.564)):
        p.rod((0, v, 1.641), (0, v - 0.025, 1.641), r, mat)
    for j in range(14):
        a = j * tau / 14
        p.rod((0, -0.602, 1.641), (0.364 * cos(a), -0.602, 1.641 + 0.364 * sin(a)), 0.017, "gilt")
        p.rod(
            (0.239 * cos(a), -0.603, 1.641 + 0.239 * sin(a)),
            (0.239 * cos(a), -0.644, 1.641 + 0.239 * sin(a)),
            0.047,
            ("red", "paper", "aqua")[j % 3],
        )
    kit.ring(0.377, 0.022, (0, -0.611, 1.641), p.mat["ivory"], (pi / 2, 0, 0))
    p.tree(1.069, 0.638, 1.075, True, base=0.219)


def folded_chapel(p):
    """A long copper fold above the nave. Its separate carillon frames the garden."""
    x = -0.191
    for i in range(21):
        u = (i - 10) * 0.087
        h = 2.634 - abs(u) * 2.669
        p.block(x + u, 0.231, 0.214, 0.084, 1.833, h, ("glass", "deep", "deep", "azure", "goldglass")[i % 5])
        p.block(x + u - 0.039, -0.694, 0.219, 0.017, 0.047, h, "ink")
    for s in (-1, 1):
        low = (x + s * 0.984, 0.234, 0.324)
        peak = (x, 0.234, 3.042)
        for i in range(11):
            y = -0.83 + 0.209 * i
            a = (low[0], y, 0.324)
            b = (peak[0], y, 3.041)
            c = (peak[0], y + 0.205, 3.041)
            d = (low[0], y + 0.205, 0.324)
            p.mesh.loft([[a, b, c, d], [(u + s * 0.068, v, z + 0.024) for u, v, z in (a, b, c, d)]], p.mat["bronze"])
            p.rod((a[0] + s * 0.068, y, a[2] + 0.022), (x + s * 0.062, y, 3.081), 0.016, "gilt")
        p.rod((low[0] + s * 0.067, -0.841, 0.296), (x, -0.841, 3.197), 0.057, "ivory")
        p.block(x + s * 0.376, -0.874, 0.22, 0.046, 0.061, 0.677, "lead")
    p.block(x, -0.821, 0.867, 0.916, 0.444, 0.086, "ivory")
    p.block(x, -0.821, 0.814, 0.885, 0.391, 0.061, "team")
    p.block(x, -0.715, 0.217, 0.452, 0.043, 0.59, "deep")
    for i in (-1, 1):
        p.block(x + i * 0.116, -0.754, 0.225, 0.198, 0.054, 0.504, "wood")
    # A continuous plinth and the coloured glass of the west aisle.
    p.block(-1.168, 0.214, 0.214, 0.259, 1.964, 0.148, "stone")
    p.block(-1.222, 0.214, 0.364, 0.089, 1.943, 0.099, "team")
    for i in range(9):
        y = -0.651 + i * 0.216
        p.block(-1.093, y, 0.464, 0.121, 0.154, 0.267, "sky" if i % 2 else "deep")
        p.rod((-1.288, y, 0.219), (-1.059, y, 0.827), 0.037, "ivory")
    kit.ring(0.248, 0.026, (x, -0.773, 1.571), p.mat["gilt"], (pi / 2, 0, 0))
    for i in range(10):
        a = tau * i / 10
        p.rod((x, -0.773, 1.571), (x + 0.239 * cos(a), -0.773, 1.571 + 0.239 * sin(a)), 0.012, "gilt")
    # Vertical slabs carry the bells on narrow exposed bronze beams.
    for s in (-1, 1):
        p.block(0.988 + s * 0.181, -0.503, 0.213, 0.088, 0.414, 2.016 + 0.166 * s, "ivory")
    for i in range(3):
        z = 1.173 + i * 0.312
        p.block(0.987, -0.498, z + 0.175, 0.429, 0.217, 0.047, "lead")
        p.turned(0.987, -0.54, z, [(0, 0.122), (0.039, 0.116), (0.092, 0.081), (0.18, 0.047)], "gilt")
    p.tree(0.975, 0.84, 1.16, True, base=0.219)


def rotunda(p, modern):
    """A ribbed dome on a light-filled drum with a deep, shaded ambulatory."""
    x, y = 0, 0.21
    p.post(x, y, 0.216, 1.032, 0.791, "deep" if modern else "terra")
    for i in range(20):
        a = tau * i / 20
        u, v = cos(a), sin(a)

        def at(r, z):
            return (x + r * u, y + r * v, z)

        p.block(*at(0.801, 0.432), 0.077, 0.14, 0.61, "azure" if modern else "aqua", a)
        p.block(*at(0.819, 0.214), 0.09, 0.052, 0.983, "ivory", a + 0.13)
        if i != 15:
            p.post(*at(1.05, 0.22), 0.971, 0.044 if modern else 0.068, "ivory")
            p.post(*at(1.05, 0.22), 0.134, 0.087, "stone")
            p.post(*at(1.05, 1.068), 0.127, 0.093, "ivory")
        p.block(*at(0.847, 1.491), 0.083, 0.128, 0.335, "deep", a)
        p.rod(at(0.877, 1.823), at(0.943, 1.899), 0.024, "gilt")
    p.post(x, y, 1.191, 0.102, 1.21, "ivory")
    p.post(x, y, 1.292, 0.093, 1.151, "team")
    p.post(x, y, 1.382, 0.049, 1.187, "gilt")
    p.post(x, y, 1.426, 0.421, 0.847, "ivory")
    p.arch(0, -0.62, 0.224, 0.519, 0.785, False, "pine", "stone", 0.079)
    if modern:
        # A second, shallow saucer shades a continuous band of blue clerestory glass.
        p.post(x, y, 1.85, 0.115, 1.039, "ivory")
        p.post(x, y, 1.954, 0.177, 0.881, "deep")
        p.dome(x, y, 2.122, 0.968, 0.672, "goldglass")
        p.block(0, -0.974, 1.117, 0.999, 0.604, 0.087, "ivory")
        for s in (-1, 1):
            p.block(s * 0.481, -1.178, 0.217, 0.056, 0.136, 0.916, "lead")
            p.tree(s * 1.029, -0.833, 0.716, base=0.219)
    else:
        p.dome(x, y, 1.869, 0.943, 0.919, "tile")
        # Matching tall lantern towers and striped drums above low outer roofs.
        for s in (-1, 1):
            xx = s * 1.007
            p.turned(xx, 0.985, 0.211, [(0, 0.24), (0.26, 0.238), (2.104, 0.182)], "wall", 8)
            for i in range(8):
                p.post(xx, 0.985, 0.555 + 0.212 * i, 0.046, 0.24 - i * 0.006, "brick")
            p.post(xx, 0.985, 2.228, 0.12, 0.323, "stone")
            for j in range(8):
                a = j * tau / 8
                p.post(xx + 0.188 * cos(a), 0.985 + 0.188 * sin(a), 2.342, 0.498, 0.029, "chalk")
            p.post(xx, 0.985, 2.769, 0.092, 0.29, "team")
            p.dome(xx, 0.985, 2.856, 0.318, 0.326)
        p.tree(-1.037, -0.853, 0.825, base=0.219)


def pagoda(p, modern):
    """A lantern pavilion with cast balconies, or broad floating roofs over a glazed hall."""
    x, y = 0.108, 0.278
    p.block(x, y, 0.212, 1.563, 1.426, 0.844, "deep" if modern else "red")
    for s in (-1, 1):
        for j in range(5):
            a = (j - 2) * 0.299
            p.block(x + a, y + s * 0.723, 0.317, 0.226, 0.047, 0.619, "glass" if modern else "pine")
            p.block(x + a - 0.133, y + s * 0.748, 0.219, 0.058, 0.087, 0.784, "red" if modern else "gilt")
            p.block(x + s * 0.789, y + a, 0.304, 0.059, 0.198, 0.621, "paper" if not modern else "azure")
            p.block(x + s * 0.807, y + a - 0.128, 0.218, 0.072, 0.05, 0.771, "red" if modern else "pine")
    p.block(x, -0.507, 0.217, 0.47, 0.093, 0.652, "ink")
    for j in range(3 if modern else 4):
        z = 0.963 + j * (0.873 if modern else 0.766)
        w = 2.413 - 0.333 * j
        if modern:
            p.block(x, y, z - 0.067, w - 0.102, w * 0.78, 0.078, "team")
            p.block(x, y, z, w, w * 0.82, 0.066, "ivory")
            p.roof(x, y, z + 0.074, w, w * 0.82, 0.257, "ink", trim="red")
        else:
            p.roof(x, y, z, w, w * 0.857, 0.405, "jade", trim="team")
        if j == (2 if modern else 3):
            p.post(x, y, z + 0.272, 0.564, 0.044, "bronze")
            for k in range(5):
                p.post(x, y, z + 0.454 + 0.069 * k, 0.036, 0.143 - 0.016 * k, "gilt")
            p.rod((x, y, z + 0.803), (x, y, z + 1.046), 0.051, "gilt", 0.003)
            break
        a = w * 0.545
        p.block(x, y, z + 0.242, a, a * 0.802, 0.607, "deep" if modern else "red")
        p.block(x, y, z + 0.392, a + 0.331, a * 0.802 + 0.331, 0.067, "ivory" if modern else "stone")
        for s in (-1, 1):
            for k in range(5):
                t = (k - 2) * a * 0.189
                p.block(x + t, y + s * 0.407 * a, z + 0.486, 0.119, 0.041, 0.277, "sky" if modern else "paper")
                p.block(x + s * 0.511 * a, y + t * 0.8, z + 0.486, 0.039, 0.112, 0.292, "sky" if modern else "paper")
                if not modern:
                    p.post(x + t * 1.126, y + s * (a * 0.412 + 0.129), z + 0.441, 0.167, 0.019, "red")
                    p.post(x + s * (a * 0.51 + 0.123), y + t * 0.936, z + 0.441, 0.167, 0.019, "red")
            if not modern:
                p.block(x, y + s * (a * 0.412 + 0.129), z + 0.587, a + 0.242, 0.035, 0.035, "gilt")
                p.block(x + s * (a * 0.51 + 0.123), y, z + 0.587, 0.035, a * 0.8 + 0.23, 0.035, "gilt")
    p.tree(-1.048, -0.417, 1.08, True, base=0.217)
    p.lantern(x - 0.469, -0.643, 0.937, 0.908)
    p.lantern(x + 0.469, -0.643, 0.937, 0.908)


def build(culture, modern):
    p = Yard(culture, 512 if modern else 311, 1.5)
    for name, colour in (
        ("deep", (0.018, 0.06, 0.109)),
        ("azure", (0.084, 0.411, 0.536)),
        ("sky", (0.19, 0.584, 0.734)),
        ("terra", (0.48, 0.135, 0.051)),
        ("goldglass", (0.937, 0.444, 0.061)),
    ):
        p.mat[name] = kit.paint("sanctuary_" + name, colour, roughness=0.23, metallic=0.28)
    if modern:
        p.mat["stone"] = kit.paint("travertine", (0.788, 0.773, 0.699))
    p.terrace(0, 0.14, 0.013, 2.69, 2.536, 0.204)
    p.path(0, 0.155, 2.61, 2.471, 11, 11, z=0.193)
    p.steps(0, -1.137, 0.219, 1.042, 3, 0.113)
    if p.east:
        pagoda(p, modern)
    elif p.south:
        rotunda(p, modern)
    elif modern:
        folded_chapel(p)
    else:
        cathedral(p)
    for s in (-1, 1):
        x = s * 0.829
        p.post(x, -1.242, 0.012, 0.093, 0.157, "stone")
        p.post(x, -1.242, 0.094, 0.396, 0.039, "ink")
        p.post(x, -1.242, 0.49, 0.169, 0.072, "paper")
        p.post(x, -1.242, 0.655, 0.044, 0.095, "gilt")
    p.finish("temple", era="modern" if modern else "industrial")
