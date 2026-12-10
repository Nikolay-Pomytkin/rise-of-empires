"""Ground details ("doodads"): small, low things scattered over the land
between buildings, eight per biome: pebbles, tufts, flowers, twigs, bones,
snow drifts and the like.

The game draws them flat on the ground, under roads, fields, buildings and
units, with no depth sorting, so every one stays low (under about a quarter
of a tile, tufts a little more) and inside about 0.6 of a tile across. They
have no team colour and no ground pad: they sit straight on the terrain
texture, so their colours are kept near the terrain's own and not much
darker. Each is built at the origin on Z = 0 (its ground origin, which the
game places on the map), with nothing below the ground.

`DOODADS` lists them for `render_all.py`: biome -> [(name, builder, across,
top)], in the order `post.py` writes them to `art.roe` (keep the order
stable and add new ones at the end). Builders model things at about their
real size; `build` then scales each one evenly to be `across` tiles wide at
its widest, or less if that would make it taller than `top`, so every one
reads at the map's scale.
"""

import math
import random

import bmesh
import bpy
from mathutils import Matrix, Vector, noise

import fields
from kit import paint
from rares import Batch, _tinted

# Texture pixels per world pixel: small, low things, many of them on a map,
# like the rare sites.
DENSITY = 2
# What every doodad fits inside (world bounds lo, hi), with its shadow.
BOUNDS = ((-0.34, -0.34, 0.0), (0.34, 0.34, 0.32))




def build(builder, across, top):
    """Make one doodad and scale it about its ground origin to `across`
    tiles at its widest, at most `top` tall. Returns its (width, depth,
    height) in tiles."""
    builder()
    meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    bpy.context.view_layer.update()

    def extent():
        pts = [o.matrix_world @ Vector(c) for o in meshes for c in o.bound_box]
        return tuple(max(p[i] for p in pts) - min(p[i] for p in pts) for i in range(2)) + (max(p.z for p in pts),)

    w, d, h = extent()
    s = min(across / max(w, d), top / h)
    for obj in meshes:
        if obj.parent is None:
            obj.location *= s
            obj.scale *= s
    bpy.context.view_layer.update()
    return extent()


# -----------------------------------------------------------------------------
# Materials
# -----------------------------------------------------------------------------


def _coat(mat, colour, low, high, scale=9.0, roughness=None):
    """Mix `colour` over a `paint` material where the surface faces up
    (world normal Z), broken up by noise: moss on a stone's top, snow on
    its shoulders. Faces whose up-ness plus noise passes `low` start to
    take it, and are covered by `high`."""
    if mat.get("coat"):
        return mat
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    bsdf = nodes["Principled BSDF"]
    under = bsdf.inputs["Base Color"].links[0].from_socket
    geo = nodes.new("ShaderNodeNewGeometry")
    split = nodes.new("ShaderNodeSeparateXYZ")
    links.new(geo.outputs["Normal"], split.inputs["Vector"])
    patchy = nodes.new("ShaderNodeTexNoise")
    patchy.inputs["Scale"].default_value = scale
    patchy.inputs["Detail"].default_value = 4.0
    coord = nodes.new("ShaderNodeTexCoord")
    links.new(coord.outputs["Object"], patchy.inputs["Vector"])
    cover = nodes.new("ShaderNodeMath")
    cover.operation = "ADD"
    links.new(split.outputs["Z"], cover.inputs[0])
    links.new(patchy.outputs["Fac"], cover.inputs[1])
    edge = nodes.new("ShaderNodeMapRange")
    edge.inputs["From Min"].default_value = low
    edge.inputs["From Max"].default_value = high
    links.new(cover.outputs[0], edge.inputs["Value"])
    mix = nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    links.new(edge.outputs["Result"], mix.inputs["Factor"])
    links.new(under, mix.inputs["A"])
    mix.inputs["B"].default_value = (*colour, 1.0)
    links.new(mix.outputs["Result"], bsdf.inputs["Base Color"])
    if roughness is not None:
        rough = nodes.new("ShaderNodeMapRange")
        rough.inputs["To Min"].default_value = bsdf.inputs["Roughness"].default_value
        rough.inputs["To Max"].default_value = roughness
        links.new(edge.outputs["Result"], rough.inputs["Value"])
        links.new(rough.outputs["Result"], bsdf.inputs["Roughness"])
    mat["coat"] = 1
    return mat


def _banded(mat, colour, spacing=0.035, strength=0.5):
    """Layers in a sedimentary rock: soft bands of `colour` up its height
    (object Z), wavering with noise."""
    if mat.get("bands"):
        return mat
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    bsdf = nodes["Principled BSDF"]
    under = bsdf.inputs["Base Color"].links[0].from_socket
    coord = nodes.new("ShaderNodeTexCoord")
    wave = nodes.new("ShaderNodeTexWave")
    wave.wave_type = "BANDS"
    wave.bands_direction = "Z"
    wave.inputs["Scale"].default_value = 1.0 / spacing
    wave.inputs["Distortion"].default_value = 3.0
    wave.inputs["Detail"].default_value = 2.0
    links.new(coord.outputs["Object"], wave.inputs["Vector"])
    amount = nodes.new("ShaderNodeMath")
    amount.operation = "MULTIPLY"
    amount.inputs[1].default_value = strength
    links.new(wave.outputs["Fac"], amount.inputs[0])
    mix = nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    links.new(amount.outputs[0], mix.inputs["Factor"])
    links.new(under, mix.inputs["A"])
    mix.inputs["B"].default_value = (*colour, 1.0)
    links.new(mix.outputs["Result"], bsdf.inputs["Base Color"])
    mat["bands"] = 1
    return mat


def _snow():
    return paint("dd_snow", SNOW, (0.48, 0.54, 0.66), scale=7, roughness=0.55)


# -----------------------------------------------------------------------------
# Geometry
# -----------------------------------------------------------------------------


def _rock(centre, radius, scale, mat, seed, rough=0.28, freq=2.2, turn=0.0, subdiv=3, smooth=True, flat_top=None, name="rock"):
    """A stone: an icosphere stretched by `scale`, its surface pushed in and
    out by noise (`rough` of its radius), cut flat at Z = 0 so nothing shows
    below the ground, and with `flat_top` (a height) planed off there."""
    bm = bmesh.new()
    c = Vector(centre)
    m = Matrix.Translation(c) @ Matrix.Rotation(turn, 4, "Z") @ Matrix.Diagonal((*scale, 1.0))
    bmesh.ops.create_icosphere(bm, subdivisions=subdiv, radius=radius, matrix=m)
    rng = random.Random(seed)
    off = Vector((rng.uniform(-90, 90), rng.uniform(-90, 90), rng.uniform(-90, 90)))
    for v in bm.verts:
        d = v.co - c
        n = d.normalized() if d.length > 1e-6 else Vector((0.0, 0.0, 1.0))
        p = d / radius * freq + off
        f = noise.noise(p) + 0.45 * noise.noise(p * 2.3) + 0.2 * noise.noise(p * 5.1)
        v.co += n * (radius * rough * f)
        if flat_top is not None and v.co.z > flat_top:
            v.co.z = flat_top + (v.co.z - flat_top) * 0.15
        v.co.z = max(v.co.z, 0.0)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for poly in mesh.polygons:
        poly.use_smooth = smooth
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.data.materials.append(mat)
    return obj


def _vary(rng, colour, spread=0.1):
    """`colour` a little lighter or darker, a touch warmer or cooler."""
    v = rng.uniform(1.0 - spread, 1.0 + spread)
    warm = rng.uniform(-0.05, 0.05)
    return (colour[0] * v * (1 + warm), colour[1] * v, colour[2] * v * (1 - warm))


def _disc(rng, radius):
    """A random point in a disc, denser toward its middle."""
    a = rng.uniform(0.0, math.tau)
    r = radius * math.sqrt(rng.random())
    return math.cos(a) * r, math.sin(a) * r


def _pebbles(batch, rng, count, colours, spread=0.2, r=(0.016, 0.034), flat=0.6, jitter=0.28):
    """Small stones lying in a loose cluster, bigger toward its middle."""
    for _ in range(count):
        x, y = _disc(rng, spread)
        near = 1.0 - math.hypot(x, y) / spread
        rr = rng.uniform(*r) * (0.75 + 0.45 * near)
        batch.blob(
            (x, y, rr * 0.25),
            rr,
            _vary(rng, rng.choice(colours), 0.1),
            scale=(1.0, rng.uniform(0.65, 0.95), flat * rng.uniform(0.8, 1.15)),
            subdiv=2,
            jitter=jitter,
            rng=rng,
            turn=rng.uniform(0, math.tau),
        )


def _tuft(plants, rng, at, count, tint, length=(0.06, 0.09), rise=(2.0, 3.0), droop=(0.8, 1.6), width=(0.009, 0.014), spread=0.035, spread_tint=0.14):
    """Grass blades springing from one root, leaning out every way."""
    base = Vector((at[0], at[1], 0.0))
    for _ in range(count):
        x, y = _disc(rng, spread)
        heading = math.atan2(y, x) + rng.uniform(-0.6, 0.6) if (x or y) else rng.uniform(0, math.tau)
        colour = _vary(rng, tint if not callable(tint) else tint(rng), spread_tint)
        plants.blade(
            base + Vector((x, y, 0.0)),
            heading,
            rng.uniform(*length),
            rng.uniform(*width),
            rise=rng.uniform(*rise),
            droop=rng.uniform(*droop),
            tint=colour,
            segments=4,
            twist=rng.uniform(0.3, 0.9),
        )


def _twig(plants, rng, start, heading, length, radius, tint, lift=0.0, forks=2, bend=0.25):
    """A thin stick lying on the ground (or poking up by `lift` per unit of
    length), bending as it goes, with a few short forks."""
    pts, radii = [], []
    p = Vector((start[0], start[1], radius))
    h = heading
    segs = 5
    for k in range(segs + 1):
        s = k / segs
        pts.append(p.copy())
        radii.append(radius * (1.0 - 0.55 * s) if k < segs else radius * 0.3)
        h += rng.uniform(-bend, bend)
        step = length / segs
        p = p + Vector((math.cos(h) * step, math.sin(h) * step, lift * step))
        p.z = max(p.z, radius * (1.0 - 0.55 * s))
    plants.tube(pts, radii, tint, sides=5)
    for _ in range(forks):
        k = rng.randint(1, segs - 2)
        side = rng.choice((-1, 1))
        fh = heading + side * rng.uniform(0.5, 0.9)
        flen = length * rng.uniform(0.2, 0.35)
        a = pts[k]
        b = a + Vector((math.cos(fh) * flen, math.sin(fh) * flen, lift * flen * 0.5))
        b.z = max(b.z, radii[k] * 0.4)
        plants.tube([a, (a + b) / 2, b], [radii[k] * 0.6, radii[k] * 0.45, radii[k] * 0.2], tint, sides=4)
    return pts, radii


# -----------------------------------------------------------------------------
# Temperate
# -----------------------------------------------------------------------------

# Albedos are much darker than the colours they show as: the sun, the sky
# fill and AgX tone mapping lift them (grass this dark shows as the grass
# terrain's green).
GRASS = (0.04, 0.08, 0.012)
GRASS_LIGHT = (0.055, 0.1, 0.016)


def t_pebbles():
    """A loose cluster of grey and brownish pebbles."""
    rng = random.Random(101)
    stones = Batch("pebbles")
    _pebbles(stones, rng, 13, [(0.13, 0.12, 0.1), (0.12, 0.1, 0.075), (0.15, 0.14, 0.13)], spread=0.2, r=(0.022, 0.042))
    stones.done(_tinted("dd_pebbles", roughness=0.8, spread=(0.85, 1.08), grain=60.0), smooth=True)
    grass = Batch("pebble_grass")
    for _ in range(3):
        x, y = _disc(rng, 0.17)
        _tuft(grass, rng, (x, y), 6, GRASS, length=(0.03, 0.05), spread=0.015)
    grass.done(fields.crop_material())


def t_mossy_stone():
    """A rounded grey stone half sunk in the ground, moss on its top, a few
    blades at its foot."""
    rng = random.Random(102)
    stone = paint("dd_mossy_stone", (0.11, 0.105, 0.095), (0.07, 0.068, 0.062), scale=7)
    _coat(stone, (0.035, 0.065, 0.012), 1.05, 1.28, scale=11.0)
    _rock((0.02, 0.02, 0.025), 0.13, (1.15, 0.9, 0.7), stone, seed=11, rough=0.2, turn=0.5)
    _rock((-0.13, -0.1, 0.0), 0.045, (1.0, 0.85, 0.7), stone, seed=12, rough=0.25)
    grass = Batch("stone_grass")
    for a in (2.0, 3.3, 4.4, 5.6):
        _tuft(grass, rng, (0.02 + math.cos(a) * 0.15, 0.02 + math.sin(a) * 0.12), 6, GRASS, length=(0.035, 0.06), spread=0.02)
    grass.done(fields.crop_material())


def t_grass_tuft():
    """A lush round tuft of grass."""
    rng = random.Random(103)
    grass = Batch("tuft")
    _tuft(grass, rng, (0.0, 0.0), 46, lambda r: r.choice((GRASS, GRASS_LIGHT)), length=(0.06, 0.1), rise=(1.8, 2.8), droop=(0.9, 1.7), spread=0.05)
    _tuft(grass, rng, (0.1, -0.06), 14, GRASS, length=(0.04, 0.065), spread=0.025)
    grass.done(fields.crop_material())


def t_tall_grass():
    """A clump of taller grass gone to seed: long blades and a few seed
    heads on fine stalks."""
    rng = random.Random(104)
    grass = Batch("tall_grass")
    _tuft(grass, rng, (0.0, 0.0), 40, lambda r: r.choice((GRASS, GRASS_LIGHT, (0.07, 0.085, 0.022))), length=(0.08, 0.13), rise=(2.0, 3.2), droop=(1.0, 1.8), width=(0.008, 0.012), spread=0.05)
    for _ in range(7):
        x, y = _disc(rng, 0.04)
        h = rng.uniform(0.2, 0.27)
        lean = Vector((rng.uniform(-0.25, 0.25), rng.uniform(-0.25, 0.25), 0.0))
        stalk = fields._curve(Vector((x, y, 0.0)), lean, h, bow=0.05, points=4)
        grass.tube(stalk, [0.004, 0.0035, 0.003, 0.0025], (0.08, 0.08, 0.03), sides=3)
        grass.spindle(stalk[-1], (stalk[-1] - stalk[-2]), 0.045, 0.007, _vary(rng, (0.16, 0.12, 0.05), 0.1))
    grass.done(fields.crop_material())


def t_wildflowers():
    """A patch of wildflowers: small white, yellow and violet heads on fine
    stems over a few leaves."""
    rng = random.Random(105)
    plants = Batch("flowers")
    heads = Batch("flower_heads")
    for _ in range(5):
        x, y = _disc(rng, 0.14)
        _tuft(plants, rng, (x, y), 5, GRASS, length=(0.03, 0.05), spread=0.015)
    colours = [(0.55, 0.55, 0.5), (0.6, 0.42, 0.05), (0.22, 0.12, 0.38)]
    for i in range(15):
        x, y = _disc(rng, 0.17)
        h = rng.uniform(0.07, 0.13)
        lean = Vector((rng.uniform(-0.2, 0.2), rng.uniform(-0.2, 0.2), 0.0))
        stem = fields._curve(Vector((x, y, 0.0)), lean, h, points=3)
        plants.tube(stem, [0.0035, 0.003, 0.0025], (0.04, 0.07, 0.015), sides=3)
        colour = _vary(rng, colours[i % 3], 0.08)
        r = rng.uniform(0.014, 0.019)
        heads.blob(stem[-1], r, colour, scale=(1.0, 1.0, 0.5), subdiv=1, ground=False)
        if colours[i % 3] is colours[0]:
            heads.blob(stem[-1] + Vector((0, 0, r * 0.4)), r * 0.38, (0.6, 0.4, 0.04), scale=(1.0, 1.0, 0.6), subdiv=1, ground=False)
    plants.done(fields.crop_material())
    heads.done(_tinted("dd_petals", roughness=0.7, spread=(0.9, 1.06), grain=90.0))


def t_twigs():
    """Fallen twigs and a small forked branch, a few dead leaves."""
    rng = random.Random(106)
    wood = Batch("twigs")
    bark = (0.09, 0.06, 0.035)
    _twig(wood, rng, (-0.22, -0.05), 0.25, 0.42, 0.013, bark, forks=3)
    _twig(wood, rng, (-0.05, 0.12), -0.9, 0.24, 0.008, _vary(rng, bark, 0.1), forks=1)
    _twig(wood, rng, (0.02, -0.16), 1.9, 0.2, 0.007, _vary(rng, (0.11, 0.08, 0.05), 0.1), forks=1)
    leaves = Batch("dead_leaves")
    for _ in range(6):
        x, y = _disc(rng, 0.2)
        leaves.blob((x, y, 0.003), 0.018, _vary(rng, (0.16, 0.08, 0.03), 0.15), scale=(1.0, 0.6, 0.12), subdiv=1, turn=rng.uniform(0, math.tau))
    wood.done(_tinted("dd_twig", roughness=0.85, spread=(0.8, 1.1), grain=80.0, stretch=(1.0, 1.0, 1.0)))
    leaves.done(_tinted("dd_leaf_litter", roughness=0.8, spread=(0.85, 1.1)))


def t_fern():
    """A low fern: arching fronds from one crown, leaflets either side
    shortening to the tip."""
    rng = random.Random(107)
    fern = Batch("fern")
    green = (0.035, 0.075, 0.012)
    fronds = 8
    for i in range(fronds):
        heading = math.tau * i / fronds + rng.uniform(-0.25, 0.25)
        length = rng.uniform(0.17, 0.23)
        d = Vector((math.cos(heading), math.sin(heading), 0.0))
        side = Vector((-d.y, d.x, 0.0))
        rise, droop = rng.uniform(1.2, 1.5), rng.uniform(1.3, 1.6)
        n = 8
        spine = [d * (length * k / n) + Vector((0, 0, length * (rise * (k / n) - droop * (k / n) ** 2) * 0.55)) for k in range(n + 1)]
        tint = _vary(rng, green, 0.12)
        fern.tube(spine, [0.004 * (1 - 0.6 * k / n) for k in range(n)] + [0.0], tint, sides=3)
        for k in range(1, n):
            s = k / n
            leaf = 0.05 * (1.0 - s) ** 0.8 + 0.012
            for sgn in (-1, 1):
                a = d * 0.35 + side * sgn
                fern.blade(spine[k], math.atan2(a.y, a.x), leaf, 0.008, rise=0.1, droop=0.4, tint=_vary(rng, tint, 0.06), segments=3, twist=0.2)
    fern.done(fields.crop_material())


def t_mushrooms():
    """A small fairy ring of pale brown mushrooms in the grass."""
    rng = random.Random(108)
    stems = Batch("mushroom_stems")
    caps = Batch("mushroom_caps")
    count = 9
    for i in range(count):
        a = math.tau * i / count + rng.uniform(-0.2, 0.2)
        rr = 0.15 * rng.uniform(0.85, 1.12)
        x, y = math.cos(a) * rr, math.sin(a) * rr * 0.92
        h = rng.uniform(0.025, 0.045)
        cap = rng.uniform(0.018, 0.026)
        tip = Vector((x + rng.uniform(-0.006, 0.006), y + rng.uniform(-0.006, 0.006), h))
        stems.tube([Vector((x, y, 0.0)), (Vector((x, y, 0.0)) + tip) / 2, tip], [0.006, 0.005, 0.005], (0.4, 0.36, 0.28), sides=5)
        caps.blob(tip + Vector((0, 0, cap * 0.05)), cap, _vary(rng, (0.2, 0.1, 0.04), 0.1), scale=(1.0, 1.0, 0.55), subdiv=2, ground=False, tilt=(rng.uniform(-0.25, 0.25), rng.uniform(-0.25, 0.25)))
    stems.done(_tinted("dd_mushroom_stem", roughness=0.6, spread=(0.92, 1.05)))
    caps.done(_tinted("dd_mushroom_cap", roughness=0.5, spread=(0.88, 1.08), grain=40.0))
    grass = Batch("ring_grass")
    for _ in range(6):
        x, y = _disc(rng, 0.2)
        _tuft(grass, rng, (x, y), 5, GRASS_LIGHT, length=(0.03, 0.05), spread=0.015)
    grass.done(fields.crop_material())


# -----------------------------------------------------------------------------
# Desert
# -----------------------------------------------------------------------------

SAND_PEBBLE = [(0.21, 0.09, 0.035), (0.12, 0.065, 0.033), (0.28, 0.17, 0.07), (0.15, 0.06, 0.025)]
STRAW = (0.4, 0.3, 0.12)


def d_pebbles():
    """Scattered warm pebbles, ochre, rust and pale."""
    rng = random.Random(201)
    stones = Batch("desert_pebbles")
    _pebbles(stones, rng, 14, SAND_PEBBLE, spread=0.22, r=(0.022, 0.042))
    stones.done(_tinted("dd_desert_pebbles", roughness=0.8, spread=(0.86, 1.08), grain=60.0), smooth=True)


def d_slab():
    """A flat sandstone slab lying in the sand, layered, with a broken
    piece beside it."""
    rng = random.Random(202)
    stone = paint("dd_sandstone", (0.34, 0.19, 0.075), (0.24, 0.13, 0.05), scale=6)
    _banded(stone, (0.2, 0.1, 0.04), spacing=0.012, strength=0.5)
    _rock((0.0, 0.02, 0.0), 0.17, (1.25, 0.95, 0.35), stone, seed=21, rough=0.24, freq=1.8, turn=0.4, flat_top=0.045, subdiv=2, smooth=False)
    _rock((-0.17, -0.13, 0.0), 0.06, (1.2, 0.8, 0.4), stone, seed=22, rough=0.22, turn=1.4, flat_top=0.025, subdiv=2, smooth=False)
    grit = Batch("slab_grit")
    _pebbles(grit, rng, 6, SAND_PEBBLE, spread=0.26, r=(0.01, 0.018))
    grit.done(_tinted("dd_slab_grit", roughness=0.85, spread=(0.88, 1.06)), smooth=True)


def d_scrub():
    """A low dry desert bush: wiry branching stems with a few grey-green
    leaves at their tips."""
    rng = random.Random(203)
    wood = Batch("scrub")
    leaves = Batch("scrub_leaves")
    stem = (0.1, 0.062, 0.034)
    for i in range(8):
        heading = math.tau * i / 8 + rng.uniform(-0.3, 0.3)
        d = Vector((math.cos(heading), math.sin(heading), 0.0))
        out = rng.uniform(0.1, 0.17)
        up = rng.uniform(0.09, 0.15)
        a = Vector((rng.uniform(-0.01, 0.01), rng.uniform(-0.01, 0.01), 0.0))
        b = a + d * out * 0.45 + Vector((0, 0, up * 0.6))
        c = a + d * out + Vector((0, 0, up))
        tint = _vary(rng, stem, 0.12)
        wood.tube([a, b, c], [0.007, 0.005, 0.002], tint, sides=4)
        for _ in range(3):
            fork = b + (c - b) * rng.uniform(0.0, 0.6)
            fh = heading + rng.uniform(-0.9, 0.9)
            tip = fork + Vector((math.cos(fh), math.sin(fh), 0.0)) * rng.uniform(0.04, 0.07) + Vector((0, 0, rng.uniform(0.02, 0.05)))
            wood.tube([fork, tip], [0.003, 0.0012], tint, sides=3)
            for _ in range(3):
                p = fork + (tip - fork) * rng.uniform(0.4, 1.0)
                leaves.blob(p, rng.uniform(0.008, 0.012), _vary(rng, (0.11, 0.11, 0.05), 0.12), scale=(1.0, 0.7, 0.6), subdiv=1, ground=False, jitter=0.2, rng=rng, turn=rng.uniform(0, math.tau))
    wood.done(_tinted("dd_scrub_wood", roughness=0.85, spread=(0.85, 1.08)))
    leaves.done(_tinted("dd_scrub_leaves", roughness=0.75, spread=(0.85, 1.1)))


def d_dry_grass():
    """A tuft of straw-coloured dry grass, some blades bent over."""
    rng = random.Random(204)
    grass = Batch("dry_grass")
    _tuft(grass, rng, (0.0, 0.0), 40, lambda r: r.choice((STRAW, (0.46, 0.36, 0.17), (0.32, 0.23, 0.1))), length=(0.07, 0.12), rise=(1.8, 3.0), droop=(1.0, 2.0), width=(0.007, 0.011), spread=0.045)
    _tuft(grass, rng, (-0.09, 0.08), 12, STRAW, length=(0.04, 0.07), spread=0.02)
    grass.done(fields.crop_material())


def _clip(poly, a, b):
    """The part of polygon `poly` [(x, y)] on the near side of the line
    halfway between points a and b (a's side)."""
    mx, my = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
    nx, ny = b[0] - a[0], b[1] - a[1]

    def side(p):
        return (p[0] - mx) * nx + (p[1] - my) * ny

    out = []
    for i, p in enumerate(poly):
        q = poly[(i + 1) % len(poly)]
        sp, sq = side(p), side(q)
        if sp <= 0:
            out.append(p)
        if (sp <= 0) != (sq <= 0):
            t = sp / (sp - sq)
            out.append((p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t))
    return out


def d_cracked_mud():
    """A patch of dried mud: thin plates with gaps between them, their
    edges curling up a little."""
    rng = random.Random(205)
    plates = Batch("mud_plates")
    seeds = []
    while len(seeds) < 15:
        p = _disc(rng, 0.25)
        if all(math.hypot(p[0] - s[0], p[1] - s[1]) > 0.075 for s in seeds):
            seeds.append(p)
    edge = 0.27
    for i, s in enumerate(seeds):
        cell = [(-edge, -edge), (edge, -edge), (edge, edge), (-edge, edge)]
        for j, o in enumerate(seeds):
            if i != j:
                cell = _clip(cell, s, o)
        if len(cell) < 3:
            continue
        cx = sum(p[0] for p in cell) / len(cell)
        cy = sum(p[1] for p in cell) / len(cell)
        # Leave a crack round each plate, and round off the patch.
        shrink = 0.8
        pts = [(cx + (x - cx) * shrink, cy + (y - cy) * shrink) for x, y in cell]
        pts = [(x * min(1.0, 0.25 / max(math.hypot(x, y), 1e-6)), y * min(1.0, 0.25 / max(math.hypot(x, y), 1e-6))) for x, y in pts]
        z1 = rng.uniform(0.008, 0.013)
        lo = [plates.bm.verts.new((x, y, 0.0)) for x, y in pts]
        hi = []
        for x, y in pts:
            curl = 0.012 * (math.hypot(x - cx, y - cy) / 0.05) ** 2
            hi.append(plates.bm.verts.new((x, y, z1 + min(curl, 0.012))))
        mid = plates.bm.verts.new((cx, cy, z1 * 0.85))
        tint = _vary(rng, (0.26, 0.15, 0.055), 0.08)
        n = len(pts)
        for k in range(n):
            m = (k + 1) % n
            plates._face([lo[k], lo[m], hi[m], hi[k]], tint)
            plates._face([hi[k], hi[m], mid], tint)
        plates._face(list(reversed(lo)), tint)
    plates.done(_tinted("dd_dry_mud", roughness=0.9, spread=(0.86, 1.06), grain=50.0, bump=0.3), smooth=False)


def d_bones():
    """Bleached bones half in the sand: a long bone with knobbed ends, two
    curved ribs and a vertebra."""
    rng = random.Random(206)
    bones = Batch("bones")
    ivory = (0.7, 0.66, 0.56)
    a, b = Vector((-0.17, -0.02, 0.0)), Vector((0.12, 0.08, 0.0))
    pts = [a + (b - a) * t + Vector((0, 0, 0.013)) for t in (0.0, 0.2, 0.5, 0.8, 1.0)]
    bones.tube(pts, [0.016, 0.01, 0.0085, 0.01, 0.016], ivory, sides=8)
    for end, side in ((a, 1), (b, -1)):
        d = (b - a).normalized()
        perp = Vector((-d.y, d.x, 0.0))
        for s in (-1, 1):
            bones.blob(end + perp * s * 0.011 + Vector((0, 0, 0.014)), 0.016, _vary(rng, ivory, 0.04), scale=(1.0, 0.9, 0.85), subdiv=2)
    for k, (cx, cy, r, a0, a1) in enumerate(((0.02, -0.1, 0.13, 0.4, 2.1), (0.08, -0.15, 0.12, 0.6, 2.2))):
        arc = [Vector((cx + math.cos(t) * r, cy + math.sin(t) * r * 0.7, 0.006 + 0.03 * math.sin((t - a0) / (a1 - a0) * math.pi))) for t in [a0 + (a1 - a0) * i / 6 for i in range(7)]]
        bones.tube(arc, [0.007, 0.0065, 0.006, 0.0055, 0.005, 0.0045, 0.003], _vary(rng, ivory, 0.05), sides=5)
    bones.blob((-0.12, 0.13, 0.012), 0.022, _vary(rng, ivory, 0.04), scale=(1.0, 0.8, 0.6), subdiv=2)
    bones.blob((-0.12, 0.13, 0.02), 0.012, _vary(rng, ivory, 0.04), scale=(0.6, 1.8, 0.6), subdiv=1)
    bones.done(_tinted("dd_bone", roughness=0.55, spread=(0.9, 1.04), grain=50.0))


def d_succulent():
    """A small low succulent: a rosette of thick pointed blue-green leaves,
    and a little offset beside it."""
    rng = random.Random(207)
    leaves = Batch("succulent")
    green = (0.2, 0.27, 0.17)

    def rosette(cx, cy, size, count):
        for ring_i, (n, tilt) in enumerate(((count, 0.55), (count - 3, 1.0), (count - 6, 1.5))):
            for i in range(n):
                heading = math.tau * i / n + ring_i * 0.4 + rng.uniform(-0.1, 0.1)
                d = Vector((math.cos(heading), math.sin(heading), 0.0))
                length = size * (1.0 - ring_i * 0.25) * rng.uniform(0.9, 1.1)
                base = Vector((cx, cy, 0.004))
                up = math.sin(tilt * 0.9)
                out = math.cos(tilt * 0.9)
                pts = [base + (d * out + Vector((0, 0, up))) * length * s + Vector((0, 0, -0.25 * length * s * s * out)) for s in (0.0, 0.35, 0.7, 1.0)]
                w = length * 0.2
                leaves.tube(pts, [w, w * 0.95, w * 0.6, 0.0], _vary(rng, green, 0.1), sides=5)

    rosette(0.0, 0.0, 0.11, 10)
    rosette(0.13, -0.08, 0.05, 8)
    leaves.done(_tinted("dd_succulent", roughness=0.45, spread=(0.88, 1.06), grain=40.0))


def d_worn_rock():
    """A wind-worn rock: smooth, rounded and layered, a little undercut."""
    stone = paint("dd_worn_rock", (0.27, 0.13, 0.05), (0.19, 0.09, 0.035), scale=5, roughness=0.8)
    _banded(stone, (0.15, 0.065, 0.028), spacing=0.022, strength=0.75)
    _rock((0.0, 0.0, 0.05), 0.16, (1.45, 0.95, 0.62), stone, seed=27, rough=0.2, freq=1.6, turn=0.7, flat_top=0.15)
    _rock((0.17, -0.1, 0.0), 0.05, (1.1, 0.9, 0.8), stone, seed=28, rough=0.2, freq=1.6)


# -----------------------------------------------------------------------------
# Winter
# -----------------------------------------------------------------------------

FROST_GRASS = (0.28, 0.25, 0.15)
SNOW = (0.56, 0.61, 0.7)


def _soft_snow():
    """Snow whose foot fades out: its alpha is the mesh's `fade`
    attribute, so a mound melts into the terrain's own snow instead of
    ending in a hard white rim."""
    mat = bpy.data.materials.get("dd_snow_soft")
    if mat:
        return mat
    mat = _snow().copy()
    mat.name = "dd_snow_soft"
    if hasattr(mat, "surface_render_method"):
        mat.surface_render_method = "DITHERED"
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    fade = nodes.new("ShaderNodeAttribute")
    fade.attribute_name = "fade"
    links.new(fade.outputs["Fac"], nodes["Principled BSDF"].inputs["Alpha"])
    return mat


def _snow_field(centre, half_a, half_b, height, seed, turn=0.0, crest=None, rings=12, sides=40, name="snow"):
    """Snow lying on the ground over an ellipse `half_a` by `half_b`
    (turned `turn` about Z), at most `height` deep, its outline and surface
    wavering with noise. A dome, or with `crest` (-1..1 across its short
    axis) a drift: rising gently to a ridge there and falling more steeply
    behind it. Its foot fades out (see `_soft_snow`)."""
    bm = bmesh.new()
    fade = bm.verts.layers.float.new("fade")
    rng = random.Random(seed)
    off = Vector((rng.uniform(-90, 90), rng.uniform(-90, 90), 0.0))
    rot = Matrix.Rotation(turn, 3, "Z")
    c = Vector(centre)

    def depth(u, v):
        if crest is None:
            return max(0.0, 1.0 - u * u - v * v) ** 1.2
        along = max(0.0, 1.0 - u * u) ** 0.8
        room = math.sqrt(max(1e-6, 1.0 - u * u))
        if v < crest * room:
            s = (v + room) / max(1e-6, (crest + 1.0) * room)
            return along * max(0.0, s) ** 1.4
        s = (room - v) / max(1e-6, (1.0 - crest) * room)
        return along * max(0.0, s) ** 0.55

    grid = []
    for k in range(rings + 1):
        t = k / rings
        row = []
        for j in range(sides if k else 1):
            a = math.tau * j / sides
            wob = 1.0 + 0.14 * noise.noise(Vector((math.cos(a) * 1.7, math.sin(a) * 1.7, 0.0)) + off)
            u, v = math.cos(a) * t, math.sin(a) * t
            z = height * depth(u, v) * (1.0 + 0.12 * noise.noise(Vector((u * 4.0, v * 4.0, 0.0)) + off))
            p = c + rot @ Vector((u * half_a * wob, v * half_b * wob, 0.0))
            vert = bm.verts.new((p.x, p.y, max(z, 0.0)))
            vert[fade] = min(1.0, max(0.0, z / (height * 0.3))) ** 1.3 if height > 0 else 0.0
            row.append(vert)
        grid.append(row)
    for j in range(sides):
        bm.faces.new((grid[0][0], grid[1][j], grid[1][(j + 1) % sides]))
    for k in range(1, rings):
        for j in range(sides):
            n = (j + 1) % sides
            bm.faces.new((grid[k][j], grid[k + 1][j], grid[k + 1][n], grid[k][n]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for poly in mesh.polygons:
        poly.use_smooth = True
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.data.materials.append(_soft_snow())
    return obj


def _snow_mound(centre, radius, scale, seed, name="snow"):
    """A low mound of snow `radius` x `scale` (x, y, depth)."""
    return _snow_field(centre, radius * scale[0], radius * scale[1], radius * scale[2], seed, name=name)


def w_snowy_stones():
    """A few grey stones, snow lying on their tops."""
    stone = paint("dd_snowy_stone", (0.09, 0.088, 0.095), (0.055, 0.055, 0.06), scale=7)
    _coat(stone, SNOW, 1.2, 1.3, scale=8.0, roughness=0.6)
    _rock((0.0, 0.03, 0.02), 0.1, (1.2, 0.95, 0.75), stone, seed=31, rough=0.25, turn=0.3)
    _rock((-0.14, -0.08, 0.01), 0.065, (1.1, 0.9, 0.7), stone, seed=32, rough=0.28)
    _rock((0.13, -0.11, 0.0), 0.05, (1.0, 0.8, 0.7), stone, seed=33, rough=0.3)
    _snow_mound((0.02, 0.0, 0.0), 0.2, (1.2, 0.9, 0.12), seed=34)


def w_frozen_grass():
    """Frost-pale dead grass poking up through a little snow."""
    rng = random.Random(302)
    grass = Batch("frozen_grass")
    _tuft(grass, rng, (0.0, 0.0), 32, lambda r: r.choice((FROST_GRASS, (0.34, 0.32, 0.22), (0.2, 0.19, 0.11))), length=(0.06, 0.11), rise=(1.8, 3.0), droop=(1.0, 2.0), width=(0.007, 0.011), spread=0.05)
    _tuft(grass, rng, (0.1, 0.07), 10, FROST_GRASS, length=(0.04, 0.06), spread=0.02)
    grass.done(fields.crop_material())
    _snow_mound((0.0, 0.0, 0.0), 0.15, (1.2, 1.0, 0.22), seed=35)


def w_twigs():
    """Dark twigs half buried in snow."""
    rng = random.Random(303)
    wood = Batch("snow_twigs")
    bark = (0.08, 0.055, 0.04)
    _twig(wood, rng, (-0.2, -0.04), 0.2, 0.38, 0.011, bark, forks=3, lift=0.08)
    _twig(wood, rng, (0.0, 0.12), -1.2, 0.22, 0.008, _vary(rng, bark, 0.1), forks=1, lift=0.05)
    wood.done(_tinted("dd_wet_twig", roughness=0.8, spread=(0.82, 1.1)))
    _snow_mound((-0.05, 0.0, 0.0), 0.16, (1.4, 0.9, 0.14), seed=36)
    _snow_mound((0.12, 0.06, 0.0), 0.08, (1.1, 1.0, 0.18), seed=37)


def w_drift():
    """A small snow drift: a long low ridge, steeper on its lee side."""
    _snow_field((0.0, 0.0, 0.0), 0.28, 0.14, 0.11, seed=38, turn=0.35, crest=-0.45)
    _snow_field((-0.1, -0.11, 0.0), 0.13, 0.08, 0.05, seed=39, turn=0.2, crest=-0.35)


def w_icy_pebbles():
    """Grey-blue pebbles glazed with ice, flecks of snow between them."""
    rng = random.Random(305)
    stones = Batch("icy_pebbles")
    _pebbles(stones, rng, 13, [(0.12, 0.13, 0.16), (0.09, 0.1, 0.12), (0.15, 0.16, 0.19)], spread=0.2, r=(0.022, 0.04))
    stones.done(_tinted("dd_icy_pebbles", roughness=0.18, spread=(0.86, 1.08), grain=60.0, coat=0.6), smooth=True)
    flecks = Batch("snow_flecks")
    for _ in range(8):
        x, y = _disc(rng, 0.22)
        flecks.blob((x, y, 0.0), rng.uniform(0.012, 0.022), SNOW, scale=(1.0, 0.8, 0.25), subdiv=1, turn=rng.uniform(0, math.tau))
    flecks.done(_tinted("dd_flecks", roughness=0.55, spread=(0.95, 1.03)))


def w_dead_bush():
    """A small leafless bush, snow caught in its forks and drifted round
    its foot."""
    rng = random.Random(306)
    wood = Batch("dead_bush")
    snow = Batch("bush_snow")
    bark = (0.08, 0.055, 0.04)
    for i in range(7):
        heading = math.tau * i / 7 + rng.uniform(-0.3, 0.3)
        d = Vector((math.cos(heading), math.sin(heading), 0.0))
        a = Vector((0.0, 0.0, 0.0))
        b = d * 0.05 + Vector((0, 0, 0.08))
        c = d * rng.uniform(0.11, 0.15) + Vector((0, 0, rng.uniform(0.15, 0.2)))
        wood.tube([a, b, c], [0.008, 0.005, 0.0015], _vary(rng, bark, 0.1), sides=4)
        for _ in range(2):
            fork = b + (c - b) * rng.uniform(0.1, 0.6)
            fh = heading + rng.uniform(-1.0, 1.0)
            tip = fork + Vector((math.cos(fh), math.sin(fh), 0.0)) * rng.uniform(0.04, 0.07) + Vector((0, 0, rng.uniform(0.03, 0.06)))
            wood.tube([fork, tip], [0.0035, 0.001], bark, sides=3)
            snow.blob(fork + Vector((0, 0, 0.006)), rng.uniform(0.01, 0.014), SNOW, scale=(1.2, 1.0, 0.55), subdiv=1, ground=False, jitter=0.2, rng=rng)
    wood.done(_tinted("dd_dead_bush", roughness=0.85, spread=(0.82, 1.1)))
    snow.done(_tinted("dd_bush_snow", roughness=0.55, spread=(0.95, 1.03)))
    _snow_mound((0.0, 0.0, 0.0), 0.12, (1.2, 1.0, 0.3), seed=41)


def w_branch():
    """A fallen branch with a ridge of snow along its top."""
    rng = random.Random(307)
    wood = Batch("snow_branch")
    snow = Batch("branch_snow")
    bark = (0.09, 0.065, 0.045)
    pts, radii = _twig(wood, rng, (-0.25, -0.08), 0.32, 0.5, 0.02, bark, forks=3, bend=0.15)
    for p, r in zip(pts[:-1], radii[:-1]):
        snow.blob(p + Vector((0, 0, r * 0.75)), r * 0.95, SNOW, scale=(1.8, 1.0, 0.55), subdiv=2, ground=False, turn=0.32)
    wood.done(_tinted("dd_branch", roughness=0.85, spread=(0.8, 1.1), grain=80.0))
    snow.done(_tinted("dd_branch_snow", roughness=0.55, spread=(0.95, 1.03)))
    _snow_mound((0.0, -0.02, 0.0), 0.18, (1.5, 0.7, 0.12), seed=42)


def w_snowy_rock():
    """A rock a little bigger than the stones, its top under snow."""
    stone = paint("dd_snowy_rock", (0.09, 0.09, 0.095), (0.055, 0.055, 0.06), scale=6)
    _coat(stone, SNOW, 1.12, 1.24, scale=7.0, roughness=0.6)
    _rock((0.0, 0.0, 0.04), 0.15, (1.15, 0.95, 0.8), stone, seed=43, rough=0.3, freq=1.8, smooth=False)
    _snow_mound((0.0, 0.0, 0.0), 0.22, (1.15, 1.0, 0.13), seed=44)


DOODADS = {
    "temperate": [
        ("pebbles", t_pebbles, 0.5, 0.2),
        ("mossy_stone", t_mossy_stone, 0.52, 0.22),
        ("grass_tuft", t_grass_tuft, 0.5, 0.28),
        ("tall_grass", t_tall_grass, 0.5, 0.3),
        ("wildflowers", t_wildflowers, 0.56, 0.24),
        ("twigs", t_twigs, 0.58, 0.12),
        ("fern", t_fern, 0.56, 0.2),
        ("mushrooms", t_mushrooms, 0.5, 0.14),
    ],
    "winter": [
        ("snowy_stones", w_snowy_stones, 0.52, 0.2),
        ("frozen_grass", w_frozen_grass, 0.5, 0.28),
        ("twigs", w_twigs, 0.58, 0.12),
        ("drift", w_drift, 0.58, 0.12),
        ("icy_pebbles", w_icy_pebbles, 0.5, 0.2),
        ("dead_bush", w_dead_bush, 0.5, 0.3),
        ("branch", w_branch, 0.58, 0.14),
        ("snowy_rock", w_snowy_rock, 0.5, 0.24),
    ],
    "desert": [
        ("pebbles", d_pebbles, 0.5, 0.2),
        ("slab", d_slab, 0.56, 0.12),
        ("scrub", d_scrub, 0.52, 0.26),
        ("dry_grass", d_dry_grass, 0.5, 0.28),
        ("cracked_mud", d_cracked_mud, 0.58, 0.05),
        ("bones", d_bones, 0.52, 0.12),
        ("succulent", d_succulent, 0.48, 0.2),
        ("worn_rock", d_worn_rock, 0.54, 0.2),
    ],
}
