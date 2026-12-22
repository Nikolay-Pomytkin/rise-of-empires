"""Realistic trees, built from bark-covered limbs and thousands of small
alpha-cut leaf cards, the way game foliage usually is.

Each biome has three species, picked by variant (the game draws a node's
tree by its id, so neighbours differ):

- temperate: an oak, a birch and a spruce;
- winter: three snow-laden conifers (a spruce, a fir and a pine);
- desert: a date palm, an acacia and a pair of palms.

Leaf cards carry a per-card tint (the `tint` colour attribute): a little
random variation, darker deeper inside the crown, the way sunlight falls off
through foliage. Snow (winter) whitens whatever faces up.
"""

import math
import random

import bmesh
import bpy
from mathutils import Vector

import kit

# -----------------------------------------------------------------------------
# Materials
# -----------------------------------------------------------------------------


def bark(name, base, dark, scale=14.0, snow=0.0):
    """Bark: deep vertical furrows (stretched noise) in two tones, with snow
    lying on top of limbs in winter."""
    mat = bpy.data.materials.get(name)
    if mat:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    nodes, links = nt.nodes, nt.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 0.92
    coord = nodes.new("ShaderNodeTexCoord")
    stretch = nodes.new("ShaderNodeMapping")
    stretch.inputs["Scale"].default_value = (scale, scale, scale * 0.18)
    links.new(coord.outputs["Object"], stretch.inputs["Vector"])
    furrows = nodes.new("ShaderNodeTexNoise")
    furrows.inputs["Detail"].default_value = 6.0
    furrows.inputs["Roughness"].default_value = 0.65
    links.new(stretch.outputs["Vector"], furrows.inputs["Vector"])
    ramp = nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position = 0.35
    ramp.color_ramp.elements[0].color = (*dark, 1.0)
    ramp.color_ramp.elements[1].position = 0.7
    ramp.color_ramp.elements[1].color = (*base, 1.0)
    links.new(furrows.outputs["Fac"], ramp.inputs["Fac"])
    bump = nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.6
    bump.inputs["Distance"].default_value = 0.03
    links.new(furrows.outputs["Fac"], bump.inputs["Height"])
    links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    color = ramp.outputs["Color"]
    if snow > 0.0:
        color = _snow_over(nt, color, snow)
    links.new(color, bsdf.inputs["Base Color"])
    mat["team"] = 0
    return mat


def _snow_over(nt, color, amount):
    """Mix snow over `color` where the surface faces up (world normal Z),
    broken up by noise."""
    nodes, links = nt.nodes, nt.links
    geo = nodes.new("ShaderNodeNewGeometry")
    split = nodes.new("ShaderNodeSeparateXYZ")
    links.new(geo.outputs["Normal"], split.inputs["Vector"])
    up = nodes.new("ShaderNodeMath")
    up.operation = "ABSOLUTE"
    links.new(split.outputs["Z"], up.inputs[0])
    patchy = nodes.new("ShaderNodeTexNoise")
    patchy.inputs["Scale"].default_value = 9.0
    patchy.inputs["Detail"].default_value = 3.0
    coord = nodes.new("ShaderNodeTexCoord")
    links.new(coord.outputs["Object"], patchy.inputs["Vector"])
    cover = nodes.new("ShaderNodeMath")
    cover.operation = "ADD"
    links.new(up.outputs[0], cover.inputs[0])
    links.new(patchy.outputs["Fac"], cover.inputs[1])
    # Faces well up, broken by noise: more of them with more `amount`.
    edge = nodes.new("ShaderNodeMapRange")
    edge.inputs["From Min"].default_value = 1.55 - 0.4 * amount
    edge.inputs["From Max"].default_value = 1.75 - 0.4 * amount
    links.new(cover.outputs[0], edge.inputs["Value"])
    mix = nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    mix.inputs["B"].default_value = (0.86, 0.9, 0.96, 1.0)
    links.new(edge.outputs["Result"], mix.inputs["Factor"])
    links.new(color, mix.inputs["A"])
    return mix.outputs["Result"]


def leaves(name, color, dark, kind="broad", snow=0.0):
    """Leaf cards: each card's UV square holds a cluster of leaves (broad),
    or a spray of needles (needle), cut out
    by alpha. The per-card `tint` attribute darkens and varies each card."""
    mat = bpy.data.materials.get(name)
    if mat:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    if hasattr(mat, "surface_render_method"):
        mat.surface_render_method = "DITHERED"
    mat.use_backface_culling = False
    nt = mat.node_tree
    nodes, links = nt.nodes, nt.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 0.62
    if "Specular IOR Level" in bsdf.inputs:
        bsdf.inputs["Specular IOR Level"].default_value = 0.3

    coord = nodes.new("ShaderNodeTexCoord")
    uv = coord.outputs["UV"]
    # Leaf shapes.
    shape = nodes.new("ShaderNodeMapping")
    cells = nodes.new("ShaderNodeTexVoronoi")
    cells.inputs["Randomness"].default_value = 0.85
    # The leaves must stay several pixels across in the final sprite, or the
    # dithered alpha averages them away.
    if kind == "needle":
        shape.inputs["Scale"].default_value = (1.0, 2.6, 1.0)
        cells.inputs["Scale"].default_value = 2.6
        cutoff = 0.42
    else:
        shape.inputs["Scale"].default_value = (1.0, 1.0, 1.0)
        cells.inputs["Scale"].default_value = 3.4
        cutoff = 0.4
    links.new(uv, shape.inputs["Vector"])
    links.new(shape.outputs["Vector"], cells.inputs["Vector"])
    leaf = nodes.new("ShaderNodeMapRange")
    leaf.inputs["From Min"].default_value = cutoff
    leaf.inputs["From Max"].default_value = cutoff - 0.06
    links.new(cells.outputs["Distance"], leaf.inputs["Value"])
    # Fade toward the card's edge, so its square never shows.
    centre = nodes.new("ShaderNodeVectorMath")
    centre.operation = "DISTANCE"
    centre.inputs[1].default_value = (0.5, 0.5, 0.0)
    links.new(uv, centre.inputs[0])
    edge = nodes.new("ShaderNodeMapRange")
    edge.inputs["From Min"].default_value = 0.5
    edge.inputs["From Max"].default_value = 0.34
    links.new(centre.outputs["Value"], edge.inputs["Value"])
    alpha = nodes.new("ShaderNodeMath")
    alpha.operation = "MULTIPLY"
    links.new(leaf.outputs["Result"], alpha.inputs[0])
    links.new(edge.outputs["Result"], alpha.inputs[1])
    links.new(alpha.outputs[0], bsdf.inputs["Alpha"])

    # Colour: each leaf a little different, then the card's tint.
    ramp = nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].color = (*dark, 1.0)
    ramp.color_ramp.elements[1].color = (*color, 1.0)
    links.new(cells.outputs["Color"], ramp.inputs["Fac"])
    tint = nodes.new("ShaderNodeAttribute")
    tint.attribute_name = "tint"
    shade = nodes.new("ShaderNodeMix")
    shade.data_type = "RGBA"
    shade.blend_type = "MULTIPLY"
    shade.inputs["Factor"].default_value = 1.0
    links.new(ramp.outputs["Color"], shade.inputs["A"])
    links.new(tint.outputs["Color"], shade.inputs["B"])
    out = shade.outputs["Result"]
    if snow > 0.0:
        out = _snow_over(nt, out, snow)
    links.new(out, bsdf.inputs["Base Color"])
    mat["team"] = 0
    return mat


# -----------------------------------------------------------------------------
# Geometry
# -----------------------------------------------------------------------------


def _basis(normal, spin):
    """Two axes across a card facing `normal`, turned `spin` about it."""
    n = normal.normalized()
    helper = Vector((0, 0, 1)) if abs(n.z) < 0.9 else Vector((1, 0, 0))
    a = n.cross(helper).normalized()
    b = n.cross(a).normalized()
    c, s = math.cos(spin), math.sin(spin)
    return a * c + b * s, b * c - a * s


class Cards:
    """A mesh of leaf cards in one material."""

    def __init__(self, name, mat):
        self.name, self.mat = name, mat
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        self.tint = self.bm.loops.layers.float_color.new("tint")

    def card(self, centre, across, along, tint):
        """A quad at `centre`; `across` and `along` are half its width and
        length (UV u and v). `tint` is an (r, g, b) multiplier."""
        corners = [
            centre - across - along,
            centre + across - along,
            centre + across + along,
            centre - across + along,
        ]
        self.panel(corners, tint)

    def panel(self, corners, tint):
        uvs = [(0, 0), (1, 0), (1, 1), (0, 1)]
        verts = [self.bm.verts.new(c) for c in corners]
        face = self.bm.faces.new(verts)
        for loop, uv in zip(face.loops, uvs):
            loop[self.uv].uv = uv
            loop[self.tint] = (*tint, 1.0)

    def finish(self, parent=None):
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        obj = bpy.data.objects.new(self.name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        obj.data.materials.append(self.mat)
        if parent is not None:
            obj.parent = parent
        return obj


def limb(start, direction, length, r0, r1, mat, verts=8):
    """A tapered branch from `start` along `direction`."""
    d = Vector(direction).normalized()
    mid = Vector(start) + d * (length / 2)
    rot = d.to_track_quat("Z", "Y").to_euler()
    return kit.cylinder(r0, length, tuple(mid), mat, verts=verts, radius_top=r1, rot=tuple(rot))


def _tint(rng, depth, spread=0.14, dark=0.55):
    """A card's tint: random brightness and a touch of hue, darker with
    `depth` (0 at the crown's surface, 1 at its core)."""
    v = (1.0 - dark * depth) * rng.uniform(1.0 - spread, 1.0 + spread)
    warm = rng.uniform(-0.05, 0.05)
    return (v * (1.0 + warm), v, v * (1.0 - warm))


def crown(cards, rng, centre, radii, count, size, squash_bottom=0.75, lift=0.0):
    """Fill an ellipsoid crown with leaf cards, denser and lighter near its
    surface, facing roughly outward."""
    c = Vector(centre)
    for _ in range(count):
        # A point in the unit ball, biased toward the surface.
        while True:
            p = Vector((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-1, 1)))
            if p.length <= 1.0:
                break
        r = p.length ** 0.35
        p = p.normalized() * r if p.length > 1e-6 else Vector((0, 0, 1))
        if p.z < 0:
            p.z *= squash_bottom
        pos = c + Vector((p.x * radii[0], p.y * radii[1], p.z * radii[2] + lift))
        out = Vector((p.x, p.y, p.z + 0.4))
        normal = out.lerp(Vector((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-1, 1))), 0.45)
        across, along = _basis(normal, rng.uniform(0, math.tau))
        s = size * rng.uniform(0.75, 1.25)
        cards.card(pos, across * s, along * s, _tint(rng, 1.0 - r))


def _branches(rng, base, height, count, reach, tilt, mat, r0):
    """Main limbs from the trunk's top part, returning their tips."""
    tips = []
    phase = rng.uniform(0, math.tau)
    for i in range(count):
        a = phase + math.tau * i / count + rng.uniform(-0.3, 0.3)
        t = rng.uniform(*tilt)
        z = base + rng.uniform(0.0, height)
        d = Vector((math.sin(t) * math.cos(a), math.sin(t) * math.sin(a), math.cos(t)))
        ln = reach * rng.uniform(0.75, 1.15)
        limb((0, 0, z), d, ln, r0, r0 * 0.35, mat)
        tips.append(Vector((0, 0, z)) + d * ln)
    return tips


def roots(rng, trunk_r, mat, count=5, length=0.3):
    phase = rng.uniform(0, math.tau)
    for i in range(count):
        a = phase + math.tau * i / count + rng.uniform(-0.3, 0.3)
        d = Vector((math.cos(a), math.sin(a), -0.45))
        limb((trunk_r * 0.3 * math.cos(a), trunk_r * 0.3 * math.sin(a), 0.14), d, length * rng.uniform(0.8, 1.2), trunk_r * 0.6, trunk_r * 0.15, mat, verts=6)


# -----------------------------------------------------------------------------
# Species
# -----------------------------------------------------------------------------

GREEN = ((0.16, 0.3, 0.07), (0.05, 0.13, 0.03))
BIRCH_GREEN = ((0.26, 0.38, 0.09), (0.1, 0.2, 0.04))
NEEDLES = ((0.07, 0.17, 0.08), (0.02, 0.07, 0.03))
ACACIA_GREEN = ((0.2, 0.3, 0.08), (0.08, 0.13, 0.03))
BARK = ((0.24, 0.17, 0.12), (0.09, 0.06, 0.04))


def oak(rng):
    """A broad oak: a stout trunk forking into heavy limbs under a wide,
    dense crown."""
    b = bark("oak_bark", *BARK)
    kit.cylinder(0.15, 1.0, (0, 0, 0.5), b, verts=12, radius_top=0.1)
    roots(rng, 0.15, b)
    tips = _branches(rng, 0.8, 0.3, 6, 0.75, (0.55, 0.95), b, 0.07)
    cards = Cards("oak_leaves", leaves("oak_leaf", *GREEN))
    crown(cards, rng, (0, 0, 1.75), (0.92, 0.92, 0.62), 1700, 0.11)
    for tip in tips:
        crown(cards, rng, tuple(tip + Vector((0, 0, 0.12))), (0.3, 0.3, 0.24), 140, 0.1)
    cards.finish()


def birch(rng):
    """A birch: a slender white trunk with dark marks and a tall, airy crown
    of small leaves."""
    white = bark("birch_bark", (0.86, 0.84, 0.79), (0.2, 0.19, 0.18), scale=20)
    kit.cylinder(0.08, 2.1, (0, 0, 1.05), white, verts=10, radius_top=0.035)
    limb((0.02, 0, 0.0), (0.18, -0.12, 1.0), 1.6, 0.055, 0.025, white)
    roots(rng, 0.08, white, count=4, length=0.2)
    _branches(rng, 1.0, 0.9, 7, 0.45, (0.5, 0.9), white, 0.025)
    cards = Cards("birch_leaves", leaves("birch_leaf", *BIRCH_GREEN))
    crown(cards, rng, (0, 0, 1.7), (0.5, 0.5, 0.78), 1300, 0.085)
    cards.finish()


def conifer(rng, name, height=2.5, width=0.7, droop=0.35, tiers=14, snow=0.0, sparse=1.0):
    """A conifer: a straight trunk with whorls of drooping branches, each
    clothed in sprays of needles, narrowing to a spire. `snow` lays snow on
    every upward face."""
    b = bark(f"{name}_bark", (0.22, 0.15, 0.1), (0.08, 0.05, 0.03), snow=snow * 0.45)
    kit.cylinder(0.1, height * 0.98, (0, 0, height * 0.49), b, verts=10, radius_top=0.02)
    roots(rng, 0.1, b, count=4, length=0.22)
    cards = Cards(f"{name}_needles", leaves(f"{name}_needle", *NEEDLES, kind="needle", snow=snow * 0.4))
    base = 0.45
    for tier in range(tiers):
        t = tier / (tiers - 1)
        z = base + (height - base - 0.1) * t
        reach = width * (1.0 - t) ** 0.9 + 0.08
        n = max(5, int(10 * (1.0 - t) + 5))
        phase = rng.uniform(0, math.tau)
        for i in range(n):
            a = phase + math.tau * i / n + rng.uniform(-0.2, 0.2)
            out = Vector((math.cos(a), math.sin(a), 0.0))
            sag = droop * rng.uniform(0.7, 1.2)
            tip = Vector((0, 0, z)) + out * reach + Vector((0, 0, -sag * reach))
            limb((0, 0, z), tip - Vector((0, 0, z)), (tip - Vector((0, 0, z))).length, 0.022, 0.006, b, verts=5)
            # Sprays of needles along the branch, overlapping like tiles.
            sprays = max(3, int(reach * 11 * sparse))
            for k in range(sprays):
                f = (k + 0.6) / sprays
                p = Vector((0, 0, z)).lerp(tip, f)
                side = out.cross(Vector((0, 0, 1))).normalized()
                for s in (-1, 1):
                    along = (out * 0.75 + side * s * 0.45 + Vector((0, 0, -0.25))).normalized()
                    normal = Vector((0, 0, 1)).lerp(side * s, 0.35)
                    across = along.cross(normal).normalized()
                    length = 0.26 * rng.uniform(0.8, 1.2) * (1.0 - 0.45 * t)
                    depth = 1.0 - f
                    cards.card(p + along * length * 0.45, across * length * 0.4, along * length * 0.55, _tint(rng, depth * 0.7, spread=0.1))
    cards.finish()


def spruce(rng):
    conifer(rng, "spruce", height=2.55, width=0.68, droop=0.3)


def snowy_spruce(rng):
    conifer(rng, "snow_spruce", height=2.6, width=0.66, droop=0.4, snow=1.0)


def snowy_fir(rng):
    conifer(rng, "snow_fir", height=2.3, width=0.8, droop=0.28, tiers=10, snow=1.0)


def snowy_pine(rng):
    """A tall winter pine: bare lower trunk, a narrow ragged crown, snow on
    every bough."""
    conifer(rng, "snow_pine", height=2.7, width=0.5, droop=0.2, tiers=9, snow=1.0, sparse=0.8)


def _palm_leaf():
    """Solid folded blades. Tiny alpha-cut leaflets vanish at play zoom."""
    mat = bpy.data.materials.get("date_leaf")
    if mat:
        return mat
    mat = bpy.data.materials.new("date_leaf")
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    tint = nodes.new("ShaderNodeAttribute")
    tint.attribute_name = "tint"
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 0.65
    mat.node_tree.links.new(tint.outputs["Color"], bsdf.inputs["Base Color"])
    return mat


def _frond(cards, rng, base, angle, length, rise, droop):
    """Curved central rib and two staggered ranks of tapered leaflets.

    Short upright spears emerge in yellow-green, older outer ranks bend
    under their weight and turn silver on their sun-facing edges.
    """
    out = Vector((math.cos(angle), math.sin(angle), 0.0))
    side = Vector((-math.sin(angle), math.cos(angle), 0.0))
    up = Vector((0, 0, 1))
    wind = rng.uniform(-0.16, 0.16)
    young = rise > 0.61
    tone = Vector((0.31, 0.435, 0.074) if young else (0.092, 0.238, 0.079)) * rng.uniform(0.76, 1.16)
    rib = (0.363, 0.306, 0.076)

    def spine(t):
        return base + out * (length * t) + side * (wind * t**2) + up * (rise * t - droop * t**2)

    steps = 18
    for k in range(steps):
        f = (k + 0.5) / steps
        a, b = spine(k / steps), spine((k + 1) / steps)
        radius = side * (0.016 - 0.012 * f)
        cards.panel((a - radius, b - radius, b + radius, a + radius), rib)
        if k < 2:
            continue
        tangent = (b - a).normalized()
        normal = tangent.cross(side).normalized()
        width = (0.045 + 0.173 * math.sin(math.pi * f) ** 0.64) * (0.74 if young else 1.0)
        for s in (-1, 1):
            root = spine(f + 0.008 * s)
            spread = width * rng.uniform(0.84, 1.11)
            reach = spread * (side * s + tangent * (0.36 + 0.69 * f))
            crest = root + reach * 0.51 + normal * (0.39 * spread)
            tip = root + reach + normal * (spread * rng.uniform(0.04, 0.22)) - up * (0.068 * f)
            half = tangent * rng.uniform(0.022, 0.035)
            color = tone * rng.uniform(0.81, 1.15)
            cards.panel((root - half, root + half, crest + half, crest - half), color)
            cards.panel((crest - half, crest + half, tip + half * 0.16, tip - half * 0.16), color * 1.24)


def palm(rng, base=(0.0, 0.0), height=2.3, lean=(0.15, -0.05), name="palm"):
    """A date palm: a ringed trunk curving up to a crown of arching
    fronds."""
    trunk = bark(f"{name}_trunk", (0.38, 0.3, 0.2), (0.17, 0.12, 0.08), scale=30)
    bx, by = base
    segments = 8
    prev = Vector((bx, by, 0.0))
    for k in range(1, segments + 1):
        f = k / segments
        p = Vector((bx + lean[0] * f * f * height, by + lean[1] * f * f * height, height * f))
        limb(tuple(prev), p - prev, (p - prev).length + 0.02, 0.085 - 0.02 * f, 0.08 - 0.02 * f, trunk, verts=10)
        prev = p
    top = prev
    cards = Cards(f"{name}_fronds", _palm_leaf())
    count = 21
    for i in range(count):
        a = math.tau * i / count + rng.uniform(-0.15, 0.15)
        # Young fronds stand up in the middle; old ones hang lower outside.
        young = i % 4 == 0
        _frond(
            cards,
            rng,
            top,
            a,
            rng.uniform(0.36, 0.57) if young else rng.uniform(0.77, 1.03),
            rng.uniform(0.66, 0.89) if young else rng.uniform(0.32, 0.59),
            rng.uniform(0.32, 0.5) if young else rng.uniform(0.64, 1.19),
        )
    # Dates hanging under the crown.
    fruit = kit.paint("dates", (0.55, 0.3, 0.08), (0.35, 0.18, 0.05), scale=20)
    for i in range(3):
        a = rng.uniform(0, math.tau)
        kit.sphere(0.06, tuple(top + Vector((0.1 * math.cos(a), 0.1 * math.sin(a), -0.1))), fruit, scale=(1, 1, 1.4), subdiv=1)
    cards.finish()


def acacia(rng):
    """An acacia: a forked trunk spreading into a wide, flat-topped crown."""
    b = bark("acacia_bark", (0.33, 0.25, 0.18), (0.13, 0.09, 0.06))
    kit.cylinder(0.09, 0.7, (0, 0, 0.35), b, verts=10, radius_top=0.07)
    roots(rng, 0.09, b, count=4, length=0.22)
    tips = []
    for a, t in ((0.3, 0.6), (2.4, 0.7), (4.3, 0.55), (5.5, 0.75)):
        d = Vector((math.sin(t) * math.cos(a), math.sin(t) * math.sin(a), math.cos(t)))
        limb((0, 0, 0.65), d, 0.95, 0.06, 0.025, b)
        tips.append(Vector((0, 0, 0.65)) + d * 0.95)
    cards = Cards("acacia_leaves", leaves("acacia_leaf", *ACACIA_GREEN))
    crown(cards, rng, (0, 0, 1.52), (1.0, 1.0, 0.16), 1500, 0.1, squash_bottom=0.5)
    for tip in tips:
        crown(cards, rng, tuple(tip + Vector((0, 0, 0.05))), (0.35, 0.35, 0.1), 90, 0.09)
    cards.finish()


def palm_pair(rng):
    """Two palms from one clump, leaning apart."""
    palm(rng, base=(-0.15, 0.1), height=2.1, lean=(-0.2, 0.15), name="palm_a")
    palm(rng, base=(0.15, -0.1), height=1.7, lean=(0.25, -0.1), name="palm_b")


SPECIES = {
    "temperate": (oak, birch, spruce),
    "winter": (snowy_spruce, snowy_fir, snowy_pine),
    "desert": (palm, acacia, palm_pair),
}


def tree(variant, biome="temperate"):
    """A single tree: `variant` (0, 1 or 2) is the biome's species."""
    rng = random.Random(1000 + 17 * variant + {"temperate": 0, "winter": 1, "desert": 2}[biome])
    SPECIES[biome][variant % 3](rng)


# A forest tile's trees: (species index, offset x, offset y, scale) in
# tiles, the biggest at the back (+x, +y, away from the camera) and smaller
# ones in front, so a forest reads as one canopy, not a tree per tile.
GROVES = {
    "temperate": (
        ((0, 0.12, 0.16, 0.95), (1, -0.42, -0.2, 0.78), (0, 0.42, -0.42, 0.62)),
        ((1, 0.05, 0.2, 1.0), (1, 0.42, -0.22, 0.82), (2, -0.4, -0.32, 0.7)),
        ((2, 0.1, 0.18, 1.0), (2, -0.38, -0.12, 0.8), (2, 0.36, -0.4, 0.66)),
        ((1, -.24, .12, .92), (2, .38, -.23, .76)),
        ((0, -.18, -.1, .82), (2, .34, .29, .94), (1, .17, -.46, .57)),
        ((2, -.36, .23, .83), (0, .36, -.02, .98)),
    ),
    "winter": (
        ((0, 0.1, 0.16, 1.0), (1, -0.4, -0.18, 0.8), (2, 0.38, -0.4, 0.68)),
        ((1, 0.05, 0.2, 1.0), (0, 0.42, -0.2, 0.78), (1, -0.38, -0.34, 0.66)),
        ((2, 0.1, 0.16, 1.0), (2, -0.4, -0.14, 0.82), (0, 0.36, -0.42, 0.64)),
        ((2, -.26, .04, .9), (1, .38, -.23, .75)),
        ((0, -.33, .14, .86), (0, .28, .22, .98), (2, .14, -.43, .62)),
        ((1, .29, .16, .95), (2, -.36, -.25, .89)),
    ),
    "desert": (
        ((0, 0.1, 0.15, 1.0), (0, -0.4, -0.25, 0.72)),
        ((1, 0.05, 0.12, 1.0), (0, 0.42, -0.36, 0.66)),
        ((2, 0.08, 0.12, 0.95), (1, -0.42, -0.38, 0.55)),
        ((1, -.26, .1, .84), (2, .43, -.31, .66)),
        ((0, -.38, -.12, .71), (0, .22, .23, .94), (1, .32, -.41, .52)),
        ((2, .18, .08, .94), (0, -.36, -.36, .7)),
    ),
}


def grove(variant, biome="temperate"):
    """Grove `variant` of a biome: two or three trees standing
    close together on one forest tile, their crowns reaching into the
    neighbours' so a forest closes into a canopy."""
    scene = bpy.context.scene
    for k, (species, dx, dy, scale) in enumerate(GROVES[biome][variant]):
        before = set(scene.objects)
        rng = random.Random(1000 + 17 * variant + 101 * k + {"temperate": 0, "winter": 1, "desert": 2}[biome])
        SPECIES[biome][species](rng)
        for obj in set(scene.objects) - before:
            if obj.parent is None:
                obj.location = obj.location * scale + Vector((dx, dy, 0.0))
                obj.scale = obj.scale * scale
