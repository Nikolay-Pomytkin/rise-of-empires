"""Leader portrait busts.

Each leader is the citizen's head-and-shoulders proportions, dressed from a
small table: skin, hair, beard, clothing, and headwear drawn from the leader's
time and place. Everything is built from primitives, like the rest of the art,
and rendered by render_all.py as a HUD portrait (`leader_<id>`).

The figures are stylized game portraits, not likenesses. Keep the variation
in dress and grooming; don't exaggerate features.

Coordinates: the bust faces +X, Z is up, units are tiles. The head centre is
HEAD; the face is about 0.115 in front of it.
"""

import math

from kit import box, cylinder, empty, paint, ring, sphere

HEAD = (0.0, 0.0, 1.13)

SKIN = {
    "light": ((0.9, 0.73, 0.62), (0.74, 0.52, 0.42)),
    "olive": ((0.82, 0.63, 0.48), (0.64, 0.44, 0.32)),
    "tan": ((0.74, 0.54, 0.4), (0.56, 0.37, 0.26)),
    "brown": ((0.6, 0.41, 0.29), (0.43, 0.28, 0.19)),
    "east": ((0.88, 0.72, 0.56), (0.7, 0.52, 0.38)),
    "steppe": ((0.8, 0.61, 0.45), (0.62, 0.43, 0.3)),
}

GOLD = ((1.0, 0.8, 0.3), (0.75, 0.52, 0.14))
BRONZE = ((0.78, 0.55, 0.3), (0.5, 0.33, 0.16))
IRON = ((0.55, 0.57, 0.6), (0.33, 0.35, 0.38))
FUR = ((0.42, 0.3, 0.2), (0.25, 0.17, 0.11))

# id -> look. Colours are (lit, shade) pairs or single RGB (shade derived).
LEADERS = {
    # British
    "elizabeth": dict(skin="light", hair="bob", hair_color=(0.72, 0.36, 0.16), beard=None, female=True,
                      headwear="circlet", robe=(0.4, 0.08, 0.12), ruff=True, trim=True),
    "victoria": dict(skin="light", hair="bun", hair_color=(0.26, 0.17, 0.1), beard=None, female=True,
                     headwear="small_crown", robe=(0.1, 0.09, 0.1), sash=(0.24, 0.36, 0.7)),
    # Russians
    "ivan_the_terrible": dict(skin="light", hair="long", hair_color=(0.2, 0.14, 0.1), beard="long",
                              headwear="monomakh", robe=(0.55, 0.1, 0.1), fur_collar=True, trim=True),
    "peter_the_great": dict(skin="light", hair="wig", hair_color=(0.22, 0.15, 0.1), beard=None,
                            mustache=True, headwear=None, robe=(0.18, 0.36, 0.22), buttons=True),
    # Romans
    "julius_caesar": dict(skin="light", hair="receding", hair_color=(0.42, 0.35, 0.28), beard=None,
                          headwear="laurel", laurel=(0.35, 0.5, 0.2), robe=(0.9, 0.88, 0.82),
                          sash=(0.42, 0.12, 0.36)),
    "augustus": dict(skin="light", hair="fringe", hair_color=(0.36, 0.25, 0.15), beard=None,
                     headwear="laurel", laurel=GOLD[0], robe=(0.9, 0.88, 0.82), cloak=(0.6, 0.12, 0.1)),
    # Greeks
    "alexander": dict(skin="olive", hair="curly", hair_color=(0.6, 0.42, 0.2), beard=None,
                      headwear="diadem", robe=BRONZE, metal_robe=True, cloak=(0.62, 0.12, 0.12)),
    "pericles": dict(skin="olive", hair="curly", hair_color=(0.24, 0.16, 0.1), beard="full",
                     headwear="corinthian", robe=(0.9, 0.87, 0.8), cloak=(0.2, 0.3, 0.55)),
    # Chinese
    "qin_shi_huang": dict(skin="east", hair="cap", hair_color=(0.06, 0.05, 0.05), beard="goatee",
                          mustache=True, headwear="mianguan", robe=(0.13, 0.11, 0.11),
                          cloak=(0.55, 0.12, 0.1)),
    "wu_zetian": dict(skin="east", hair="bun", hair_color=(0.06, 0.05, 0.05), beard=None, female=True,
                      headwear="phoenix", robe=(0.86, 0.66, 0.22), cloak=(0.62, 0.14, 0.14)),
    # Japanese
    "nobunaga": dict(skin="east", hair="topknot", hair_color=(0.07, 0.06, 0.05), beard=None,
                     mustache=True, headwear=None, robe=(0.12, 0.12, 0.14), trim=True),
    "tokugawa": dict(skin="east", hair="topknot", hair_color=(0.1, 0.09, 0.08), beard="goatee",
                     headwear="eboshi", robe=(0.22, 0.3, 0.2), cloak=(0.36, 0.26, 0.16)),
    # French
    "louis_xiv": dict(skin="light", hair="periwig", hair_color=(0.13, 0.09, 0.07), beard=None,
                      headwear=None, robe=(0.13, 0.2, 0.55), collar=(0.95, 0.94, 0.9), trim=True,
                      cloak=(0.13, 0.2, 0.55)),
    "napoleon": dict(skin="light", hair="cap", hair_color=(0.2, 0.14, 0.1), beard=None,
                     headwear="bicorne", robe=(0.1, 0.24, 0.17), collar=(0.68, 0.12, 0.1),
                     buttons=True, epaulettes=True),
    # Koreans
    "sejong": dict(skin="east", hair="cap", hair_color=(0.06, 0.05, 0.05), beard="goatee",
                   mustache=True, headwear="ikseongwan", robe=(0.66, 0.1, 0.1), roundel=True,
                   collar=(0.95, 0.94, 0.9)),
    "yi_sun_sin": dict(skin="east", hair="cap", hair_color=(0.07, 0.06, 0.05), beard="short",
                       headwear="tugu", robe=(0.4, 0.13, 0.1), studs=True),
    # Spanish
    "isabella": dict(skin="light", hair="parted", hair_color=(0.62, 0.4, 0.2), beard=None, female=True,
                     headwear="veil_crown", robe=(0.14, 0.2, 0.15), cloak=(0.55, 0.1, 0.12), trim=True),
    "philip_ii": dict(skin="light", hair="cap", hair_color=(0.5, 0.38, 0.22), beard="short",
                      headwear="toque", robe=(0.08, 0.08, 0.09), ruff=True, chain=True),
}

# Framing: (look-at height, framed size). Tall headwear needs more room.
# The HUD shows these in a small circle, so the face should fill most of it.
FRAMING = {"feathers": (1.2, 0.78), "kidaris": (1.17, 0.64), "khepresh": (1.17, 0.64),
           "phoenix": (1.16, 0.6), "fur_cone": (1.17, 0.64), "corinthian": (1.17, 0.64),
           "monomakh": (1.16, 0.6), "mianguan": (1.15, 0.58), "crenellated": (1.15, 0.58),
           "spangenhelm": (1.16, 0.6), "eboshi": (1.17, 0.64), "small_crown": (1.15, 0.6),
           "bicorne": (1.16, 0.62), "ikseongwan": (1.16, 0.6), "tugu": (1.17, 0.64),
           "veil_crown": (1.15, 0.6), "toque": (1.15, 0.58)}
DEFAULT_FRAMING = (1.13, 0.54)


def framing(leader_id):
    return FRAMING.get(LEADERS[leader_id].get("headwear"), DEFAULT_FRAMING)


def _mat(name, color, scale=6.0, roughness=0.85, metallic=0.0):
    """Material from a (lit, shade) pair or a single colour."""
    if isinstance(color[0], (tuple, list)):
        base, shade = color
    else:
        base, shade = color, tuple(c * 0.7 for c in color)
    return paint(name, tuple(base), tuple(shade), scale=scale, roughness=roughness, metallic=metallic)


def bust(leader_id):
    """Build the leader's bust at the origin, facing three-quarters to camera."""
    look = LEADERS[leader_id]
    root = empty(f"leader_{leader_id}")
    b = empty("body", parent=root)

    skin = _mat(f"skin_{look['skin']}", SKIN[look["skin"]], scale=3)
    hair = _mat(f"hair_{leader_id}", look["hair_color"], scale=9)
    robe = _mat(f"robe_{leader_id}", look["robe"], scale=5,
                roughness=0.6 if look.get("metal_robe") else 0.85,
                metallic=0.25 if look.get("metal_robe") else 0.0)
    gold = _mat("gold_trim", GOLD, roughness=0.3, metallic=0.7)
    dark = _mat("eye_dark", (0.08, 0.06, 0.05))

    _body(look, b, skin, robe, gold)
    _face(look, b, skin, hair, dark, gold)
    _hair(look.get("hair"), b, hair)
    _beard(look, b, hair)
    _headwear(look, leader_id, b, hair, gold)

    root.rotation_euler = (0, 0, math.radians(200))  # three-quarter view, facing the camera
    return root


def _body(look, b, skin, robe, gold):
    cylinder(0.19, 0.46, (0, 0, 0.74), robe, radius_top=0.15, parent=b)  # torso
    sphere(0.17, (0, 0, 0.94), robe, scale=(0.95, 1.3, 0.55), parent=b)  # shoulders
    cylinder(0.05, 0.08, (0, 0, 1.02), skin, parent=b)  # neck

    if "cloak" in look:
        cloak = _mat(f"cloak_{look['cloak']}", look["cloak"], scale=5)
        sphere(0.2, (-0.05, 0, 0.92), cloak, scale=(0.9, 1.35, 0.62), parent=b)
        sphere(0.025, (0.12, 0.13, 0.98), gold, parent=b)  # brooch
    if "sash" in look:
        sash = _mat(f"sash_{look['sash']}", look["sash"], scale=5)
        box((0.05, 0.42, 0.07), (0.13, 0.0, 0.86), sash, rot=(0.7, 0, 0), parent=b)
    if "collar" in look:
        collar = _mat(f"collar_{look['collar']}", look["collar"], scale=8, roughness=0.5)
        ring(0.1, 0.03, (0.01, 0, 0.985), collar, parent=b)
        ring(0.135, 0.02, (0.01, 0, 0.965), gold, parent=b)
    if look.get("ruff"):
        lace = _mat("lace", (0.96, 0.95, 0.9), scale=20)
        ring(0.1, 0.045, (0, 0, 1.0), lace, parent=b)
    if look.get("fur_collar"):
        fur = _mat("fur", FUR, scale=14)
        ring(0.085, 0.04, (0, 0, 0.995), fur, parent=b)
    if look.get("trim"):
        ring(0.065, 0.012, (0, 0, 1.0), gold, parent=b)
        box((0.02, 0.035, 0.36), (0.165, 0, 0.8), gold, parent=b)  # placket
    if look.get("buttons"):
        for i in range(4):
            sphere(0.012, (0.172, 0, 0.93 - i * 0.055), gold, parent=b)
    if look.get("epaulettes"):
        for side in (-1, 1):
            sphere(0.055, (0.0, 0.175 * side, 1.005), gold, scale=(1.0, 0.85, 0.3), parent=b)
            for i in range(5):  # the fringe over the shoulder's edge
                cylinder(0.007, 0.045, (-0.04 + i * 0.02, 0.22 * side, 0.975), gold, verts=6, parent=b)
    if look.get("roundel"):
        # The embroidered roundel on the chest of a king's robe.
        cylinder(0.055, 0.012, (0.162, 0, 0.85), gold, rot=(0, math.pi / 2, 0), parent=b)
    if look.get("studs"):
        # A studded coat of plates: rows of rivets across the chest.
        for row in range(4):
            z = 0.9 - row * 0.05
            radius = 0.19 - (z - 0.51) / 0.46 * 0.04 + 0.002
            for i in range(7):
                a = math.radians(-51 + i * 17)
                sphere(0.008, (radius * math.cos(a), radius * math.sin(a), z), gold, parent=b)
    if look.get("chain"):
        # A chain of office hanging in a V, with its pendant.
        for i in range(-5, 6):
            a = math.radians(i * 10)
            far = abs(i) / 5
            radius = 0.164 + 0.032 * far
            sphere(0.011, (radius * math.cos(a), radius * math.sin(a), 0.86 + 0.07 * far), gold, parent=b)
        sphere(0.018, (0.168, 0, 0.835), gold, scale=(0.6, 1.0, 1.3), parent=b)


def _face(look, b, skin, hair, dark, gold):
    hx, hy, hz = HEAD
    sphere(0.115, (hx, hy, hz), skin, scale=(1.0, 0.95, 1.08), parent=b)
    sphere(0.025, (0.115, 0, 1.12), skin, parent=b)  # nose
    for side in (-1, 1):
        sphere(0.026, (0.0, 0.111 * side, 1.13), skin, scale=(0.6, 0.45, 1.0), parent=b)  # ear
        eye = 0.016 if look.get("female") else 0.014
        sphere(eye, (0.1, 0.042 * side, 1.145), dark, parent=b)
        box((0.012, 0.042, 0.012), (0.105, 0.044 * side, 1.172), hair, parent=b)  # brow
        if look.get("female"):
            sphere(0.012, (0.02, 0.116 * side, 1.09), gold, parent=b)  # earring
    if look.get("female"):
        lips = _mat("lips", (0.62, 0.28, 0.27))
        box((0.012, 0.042, 0.014), (0.109, 0.0, 1.085), lips, parent=b)
    elif not look.get("beard"):
        mouth = _mat("mouth", (0.42, 0.24, 0.18))
        box((0.01, 0.045, 0.01), (0.108, 0.0, 1.085), mouth, parent=b)


def _hair(style, b, hair):
    if style is None:
        return
    back = {"receding": -0.075, "fringe": -0.05}.get(style, -0.055)
    if style != "topknot":
        sphere(0.122, (back, 0, 1.17), hair, scale=(1.0, 1.02, 0.75), parent=b)  # cap
    if style == "fringe":
        box((0.03, 0.17, 0.035), (0.085, 0, 1.215), hair, parent=b)
    if style == "curly":
        for i in range(12):
            a = math.radians(-150 + i * 27)
            sphere(0.034, (-0.02 + 0.105 * math.cos(a) * 0.6 - 0.04, 0.115 * math.sin(a), 1.2 - 0.03 * abs(math.cos(a))),
                   hair, parent=b)
    if style in ("long", "wig", "braids", "parted"):
        sphere(0.1, (-0.075, 0, 1.04), hair, scale=(0.8, 1.15, 1.6), parent=b)  # down the back
    if style == "wig":
        for side in (-1, 1):
            sphere(0.07, (-0.03, 0.105 * side, 1.07), hair, scale=(1.0, 0.7, 1.35), parent=b)
    if style == "braids":
        for side in (-1, 1):
            cylinder(0.018, 0.22, (0.01, 0.1 * side, 0.99), hair, verts=8, parent=b)
    if style == "parted":
        # Parted in the middle and swept back over the temples.
        for side in (-1, 1):
            sphere(0.075, (0.022, 0.058 * side, 1.2), hair, scale=(1.0, 0.95, 0.62), parent=b)
    if style == "periwig":
        # A full-bottomed wig: curls piled high either side of the parting
        # and falling over the shoulders.
        sphere(0.11, (-0.09, 0, 1.03), hair, scale=(0.8, 1.25, 1.7), parent=b)
        for side in (-1, 1):
            sphere(0.07, (-0.015, 0.062 * side, 1.255), hair, scale=(1.0, 0.85, 0.85), parent=b)
            for i in range(5):
                sphere(0.06, (-0.025 - 0.008 * i, (0.118 + 0.008 * i) * side, 1.19 - 0.062 * i), hair,
                       scale=(1.0, 0.75, 1.0), parent=b)
    if style == "bob":
        sphere(0.13, (-0.03, 0, 1.17), hair, scale=(1.0, 1.0, 0.8), parent=b)
        for side in (-1, 1):
            box((0.17, 0.035, 0.17), (-0.02, 0.108 * side, 1.09), hair, parent=b)
        box((0.03, 0.2, 0.04), (0.098, 0, 1.208), hair, parent=b)  # fringe
    if style == "topknot":
        # Shaved crown with the hair tied in a small knot on top.
        sphere(0.11, (-0.07, 0, 1.15), hair, scale=(0.9, 1.0, 0.7), parent=b)
        cylinder(0.022, 0.09, (-0.02, 0, 1.26), hair, verts=8, rot=(0, math.radians(60), 0), parent=b)
    if style == "bun":
        sphere(0.07, (-0.07, 0, 1.27), hair, parent=b)


def _beard(look, b, hair):
    kind = look.get("beard")
    if kind in ("full", "square", "long", "long_square", "short"):
        r = 0.075 if kind == "short" else 0.085
        sphere(r, (0.06, 0, 1.065), hair, scale=(0.75, 1.15, 1.0), parent=b)
    if kind == "square":
        box((0.06, 0.13, 0.11), (0.07, 0, 1.0), hair, parent=b)
    if kind == "long_square":
        box((0.06, 0.13, 0.17), (0.07, 0, 0.97), hair, parent=b)
    if kind == "long":
        sphere(0.065, (0.07, 0, 0.99), hair, scale=(0.7, 1.0, 1.6), parent=b)
    if kind == "goatee":
        sphere(0.03, (0.1, 0, 1.05), hair, scale=(0.8, 1.0, 1.5), parent=b)
    if kind == "pharaoh":
        box((0.025, 0.025, 0.1), (0.1, 0, 1.02), hair, parent=b)
    if look.get("mustache") or kind in ("full", "square", "long", "long_square", "short"):
        box((0.014, 0.065, 0.016), (0.113, 0, 1.098), hair, parent=b)
    if look.get("long_mustache"):
        for side in (-1, 1):
            cylinder(0.008, 0.08, (0.112, 0.03 * side, 1.07), hair, verts=6, rot=(0.25 * side, 0, 0), parent=b)


def _headwear(look, leader_id, b, hair, gold):
    kind = look.get("headwear")
    if kind is None:
        return
    if kind == "diadem":
        ring(0.118, 0.01, (0.0, 0, 1.185), gold, rot=(0, -0.15, 0), parent=b)
    elif kind == "laurel":
        leaf = _mat(f"laurel_{leader_id}", look["laurel"], scale=10,
                    roughness=0.35 if look["laurel"] == GOLD[0] else 0.8,
                    metallic=0.6 if look["laurel"] == GOLD[0] else 0.0)
        for i in range(16):
            a = 2 * math.pi * i / 16
            if math.cos(a) > 0.75:
                continue  # the wreath opens at the brow
            obj = sphere(0.024, (0.123 * math.cos(a) - 0.01, 0.123 * math.sin(a), 1.19), leaf,
                         scale=(1.7, 0.6, 0.55), parent=b)
            obj.rotation_euler = (0.0, 0.3, a + math.pi / 2)
    elif kind == "corinthian":
        bronze = _mat("bronze", BRONZE, roughness=0.35, metallic=0.7)
        crest = _mat("crest_red", (0.62, 0.1, 0.1), scale=14)
        sphere(0.135, (-0.02, 0, 1.24), bronze, scale=(1.08, 1.0, 0.78), parent=b)
        box((0.26, 0.03, 0.08), (-0.03, 0, 1.36), crest, parent=b)
    elif kind == "uraeus":
        ring(0.121, 0.011, (0.0, 0, 1.19), gold, parent=b)
        cylinder(0.012, 0.05, (0.122, 0, 1.215), gold, verts=8, parent=b)
    elif kind == "khepresh":
        blue = _mat("khepresh_blue", (0.15, 0.28, 0.6), scale=6, roughness=0.5)
        sphere(0.14, (-0.02, 0, 1.25), blue, scale=(1.05, 0.92, 1.3), parent=b)
        for i in range(10):
            a = math.radians(-60 + i * 13)
            sphere(0.009, (0.05 * math.cos(a), 0.12 * math.sin(a), 1.27 + 0.05 * math.cos(a)), gold, parent=b)
        cylinder(0.012, 0.05, (0.13, 0, 1.2), gold, verts=8, parent=b)  # uraeus
    elif kind == "kidaris":
        blue = _mat("kidaris_blue", (0.2, 0.3, 0.62), scale=6)
        cylinder(0.1, 0.18, (-0.01, 0, 1.3), blue, radius_top=0.112, parent=b)
        ring(0.105, 0.012, (-0.01, 0, 1.22), gold, parent=b)
    elif kind == "crenellated":
        cylinder(0.11, 0.09, (-0.01, 0, 1.25), gold, parent=b)
        for i in range(8):
            a = 2 * math.pi * i / 8
            box((0.03, 0.03, 0.035), (-0.01 + 0.105 * math.cos(a), 0.105 * math.sin(a), 1.31), gold,
                rot=(0, 0, a), parent=b)
    elif kind in ("feathers", "band_feathers"):
        band = _mat("headband_green", (0.2, 0.55, 0.4), scale=8)
        ring(0.12, 0.014, (0.0, 0, 1.185), band if kind == "feathers" else _mat("headband_red", (0.62, 0.16, 0.12)), parent=b)
        colors = [(0.12, 0.55, 0.3), (0.1, 0.6, 0.62), (0.72, 0.16, 0.12), (0.9, 0.72, 0.2)]
        count, spread, length = (13, 75, 0.3) if kind == "feathers" else (3, 18, 0.18)
        for i in range(count):
            a = math.radians(-spread + 2 * spread * i / max(count - 1, 1))
            feather = _mat(f"feather_{i % 4}", colors[i % 4], scale=12)
            d = length / 2 + 0.1
            box((0.012, 0.045, length), (-0.06, d * math.sin(a), 1.2 + d * math.cos(a)), feather,
                rot=(-a, 0, 0), parent=b)
    elif kind == "mianguan":
        black = _mat("lacquer", (0.08, 0.07, 0.07), roughness=0.4)
        cylinder(0.095, 0.1, (-0.01, 0, 1.24), black, parent=b)
        box((0.32, 0.17, 0.016), (0.0, 0, 1.3), black, rot=(0, 0.06, 0), parent=b)
        jade = _mat("jade", (0.3, 0.62, 0.42), roughness=0.4)
        for i in range(5):
            y = -0.06 + i * 0.03
            cylinder(0.003, 0.07, (0.155, y, 1.255), black, verts=6, parent=b)
            sphere(0.009, (0.155, y, 1.215), jade, parent=b)
    elif kind == "phoenix":
        ring(0.1, 0.012, (-0.03, 0, 1.22), gold, parent=b)
        for i in range(6):
            a = math.radians(-75 + i * 30)
            sphere(0.016, (-0.07 + 0.06 * math.cos(a), 0.075 * math.sin(a), 1.31), gold, parent=b)
        for side in (-1, 1):
            box((0.012, 0.17, 0.012), (-0.07, 0.07 * side, 1.29), gold, rot=(0.35 * side, 0, 0), parent=b)
    elif kind == "fur_cone":
        felt = _mat("felt_red", (0.5, 0.14, 0.12), scale=8)
        cylinder(0.11, 0.2, (-0.01, 0, 1.3), felt, radius_top=0.03, parent=b)
        ring(0.115, 0.032, (-0.01, 0, 1.2), _mat("fur", FUR, scale=14), parent=b)
    elif kind == "mongol_round":
        blue = _mat("hat_blue", (0.14, 0.2, 0.36), scale=8)
        sphere(0.125, (-0.01, 0, 1.22), blue, scale=(1.0, 1.0, 0.72), parent=b)
        ring(0.13, 0.014, (-0.01, 0, 1.2), gold, parent=b)
        sphere(0.022, (-0.01, 0, 1.32), gold, parent=b)
    elif kind == "monomakh":
        sphere(0.118, (-0.01, 0, 1.22), gold, scale=(1.0, 1.0, 0.9), parent=b)
        ring(0.123, 0.032, (-0.01, 0, 1.19), _mat("fur", FUR, scale=14), parent=b)
        box((0.015, 0.015, 0.07), (-0.01, 0, 1.36), gold, parent=b)
        box((0.015, 0.045, 0.015), (-0.01, 0, 1.37), gold, parent=b)
    elif kind == "spangenhelm":
        iron = _mat("iron", IRON, roughness=0.4, metallic=0.7)
        cylinder(0.125, 0.17, (-0.01, 0, 1.27), iron, radius_top=0.02, parent=b)
        ring(0.122, 0.014, (-0.01, 0, 1.19), iron, parent=b)
        box((0.012, 0.022, 0.075), (0.124, 0, 1.15), iron, parent=b)  # nose guard
    elif kind == "circlet":
        ring(0.118, 0.012, (0.0, 0, 1.19), gold, parent=b)
        pearl = _mat("pearl", (0.95, 0.94, 0.9), roughness=0.3)
        for i in range(7):
            a = math.radians(-70 + i * 23)
            sphere(0.012, (0.118 * math.cos(a), 0.118 * math.sin(a), 1.205), pearl, parent=b)
    elif kind == "small_crown":
        cylinder(0.05, 0.05, (-0.04, 0, 1.3), gold, verts=10, parent=b)
        for i in range(6):
            a = 2 * math.pi * i / 6
            sphere(0.012, (-0.04 + 0.05 * math.cos(a), 0.05 * math.sin(a), 1.33), gold, parent=b)
        sphere(0.03, (-0.04, 0, 1.31), _mat("crown_velvet", (0.55, 0.1, 0.14)), parent=b)
    elif kind == "eboshi":
        lacquer = _mat("lacquer", (0.08, 0.07, 0.07), roughness=0.4)
        sphere(0.1, (-0.06, 0, 1.3), lacquer, scale=(0.75, 0.9, 1.5), parent=b)
        cylinder(0.008, 0.2, (0.03, 0.1, 1.15), lacquer, verts=6, parent=b)  # chin cord
        cylinder(0.008, 0.2, (0.03, -0.1, 1.15), lacquer, verts=6, parent=b)
    elif kind == "headband":
        ring(0.121, 0.012, (0.0, 0, 1.185), _mat("leather_band", (0.36, 0.22, 0.13)), parent=b)
    elif kind == "bicorne":
        # Worn athwart: a low crown, the brim turned up before and behind
        # into a wide crescent, and a cockade.
        felt = _mat("felt_black", (0.07, 0.07, 0.08), scale=10)
        sphere(0.118, (-0.01, 0, 1.215), felt, scale=(0.95, 1.0, 0.55), parent=b)
        for x in (0.075, -0.1):
            for side in (-1, 1):  # each flap in two halves, its corners drooping
                half = sphere(0.15, (x, 0.072 * side, 1.3), felt, scale=(0.13, 1.0, 0.62), parent=b)
                half.rotation_euler = (-0.2 * side, 0, 0)
        for radius, x, color in ((0.026, 0.094, (0.68, 0.12, 0.1)), (0.017, 0.098, (0.95, 0.94, 0.9)),
                                 (0.009, 0.102, (0.14, 0.22, 0.55))):
            sphere(radius, (x, 0.06, 1.32), _mat(f"cockade_{radius}", color, scale=14),
                   scale=(0.35, 1.0, 1.0), parent=b)
    elif kind == "ikseongwan":
        # A king's cap: a low front, a higher dome behind it, and two wings
        # standing up at the back.
        silk = _mat("silk_black", (0.07, 0.06, 0.07), scale=10, roughness=0.5)
        sphere(0.125, (-0.005, 0, 1.225), silk, scale=(1.0, 1.0, 0.6), parent=b)
        sphere(0.1, (-0.055, 0, 1.285), silk, scale=(0.8, 0.95, 0.9), parent=b)
        for side in (-1, 1):
            sphere(0.04, (-0.135, 0.04 * side, 1.35), silk, scale=(0.22, 0.6, 0.95), parent=b)
    elif kind == "tugu":
        # A general's helmet: an iron bowl with a brow band and a peak, a
        # spike with a red tassel, and padded flaps over the ears and neck.
        iron = _mat("iron", IRON, roughness=0.4, metallic=0.7)
        red = _mat("tassel_red", (0.66, 0.12, 0.1), scale=14)
        flap = _mat("flap_red", (0.42, 0.11, 0.09), scale=8)
        sphere(0.128, (-0.01, 0, 1.24), iron, scale=(1.0, 1.0, 0.8), parent=b)
        ring(0.127, 0.012, (-0.01, 0, 1.215), gold, parent=b)
        box((0.07, 0.19, 0.012), (0.125, 0, 1.2), iron, rot=(0, 0.3, 0), parent=b)
        cylinder(0.007, 0.11, (-0.01, 0, 1.39), gold, verts=6, parent=b)
        sphere(0.032, (-0.01, 0, 1.365), red, scale=(1.0, 1.0, 1.2), parent=b)
        for side in (-1, 1):
            box((0.11, 0.022, 0.17), (-0.03, 0.12 * side, 1.1), flap, parent=b)
            for i in range(3):
                sphere(0.008, (0.0, 0.133 * side, 1.15 - i * 0.045), gold, parent=b)
        box((0.022, 0.2, 0.19), (-0.13, 0, 1.09), flap, parent=b)
    elif kind == "veil_crown":
        # An open crown of fleurons over a white veil.
        veil = _mat("veil_white", (0.95, 0.94, 0.9), scale=20)
        sphere(0.13, (-0.11, 0, 1.15), veil, scale=(1.0, 1.04, 0.8), parent=b)
        sphere(0.11, (-0.1, 0, 1.02), veil, scale=(0.7, 1.3, 1.7), parent=b)
        ring(0.12, 0.013, (-0.005, 0, 1.2), gold, parent=b)
        for i in range(8):
            a = 2 * math.pi * (i + 0.5) / 8
            x, y = -0.005 + 0.12 * math.cos(a), 0.12 * math.sin(a)
            box((0.014, 0.028, 0.045), (x, y, 1.228), gold, rot=(0, 0, a), parent=b)
            sphere(0.012, (x, y, 1.258), gold, parent=b)
    elif kind == "toque":
        # A low black cap with a narrow brim and a jewel.
        felt = _mat("felt_black", (0.07, 0.07, 0.08), scale=10)
        cylinder(0.106, 0.075, (-0.015, 0, 1.268), felt, radius_top=0.118, parent=b)
        ring(0.114, 0.012, (-0.015, 0, 1.232), felt, parent=b)
        sphere(0.014, (0.085, 0.07, 1.265), gold, parent=b)
