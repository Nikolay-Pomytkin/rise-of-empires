"""Farm fields through a growing season: the soil and the crops on it, in
the five stages the game cycles a farm through while citizens work it
(`client/src/crops.rs`):

- tilled: bare ground, freshly turned (a paddy freshly flooded);
- sprouting: rows of young shoots;
- growing: green crops, knee-high;
- ripe: golden wheat heavy in the ear, rice bowed with grain, grapes;
- harvested: stubble, the crop stood in stooks or hung up to dry.

Crops are real geometry, a great many small parts in one mesh per field:
stalks are thin tapered tubes, leaves arching ribbons, ears small spindles,
grapes beads. Every part carries its own colour in the `tint` attribute,
varied a little at random, and one material shades them all. They stay
about knee-high: the game draws fields flat under every unit, so a tall crop
could never hide the legs of a citizen standing in it.
"""

import math
import random

import bmesh
import bpy
from mathutils import Vector, noise

import kit

STAGES = ("tilled", "sprouting", "growing", "ripe", "harvested")

# Colours (linear RGB).
SPROUT = (0.2, 0.42, 0.07)
LEAF = (0.13, 0.29, 0.05)
YOUNG_EAR = (0.22, 0.36, 0.09)
STRAW = (0.62, 0.47, 0.19)
EAR = (0.66, 0.43, 0.11)
DRY_LEAF = (0.55, 0.45, 0.26)
STUBBLE = (0.52, 0.43, 0.26)
BAND = (0.42, 0.3, 0.14)
RICE_LEAF = (0.17, 0.36, 0.07)
RICE_RIPE_LEAF = (0.5, 0.44, 0.13)
RICE_GRAIN = (0.74, 0.52, 0.14)
VINE_WOOD = (0.2, 0.13, 0.08)
GRAPE = (0.12, 0.05, 0.12)

# The wind: ripe crops lean a little this way.
WIND = Vector((0.5, 0.3, 0.0))


# -----------------------------------------------------------------------------
# Materials
# -----------------------------------------------------------------------------


def crop_material():
    """Every crop part: its `tint` colour, streaked finely so nothing reads
    as plastic, and seen from both sides."""
    mat = bpy.data.materials.get("crop")
    if mat:
        return mat
    mat = bpy.data.materials.new("crop")
    mat.use_nodes = True
    mat.use_backface_culling = False
    nt = mat.node_tree
    nodes, links = nt.nodes, nt.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 0.66
    if "Specular IOR Level" in bsdf.inputs:
        bsdf.inputs["Specular IOR Level"].default_value = 0.35
    tint = nodes.new("ShaderNodeAttribute")
    tint.attribute_name = "tint"
    coord = nodes.new("ShaderNodeTexCoord")
    grain = nodes.new("ShaderNodeTexNoise")
    grain.inputs["Scale"].default_value = 90.0
    grain.inputs["Detail"].default_value = 3.0
    links.new(coord.outputs["Object"], grain.inputs["Vector"])
    vary = nodes.new("ShaderNodeMapRange")
    vary.inputs["To Min"].default_value = 0.8
    vary.inputs["To Max"].default_value = 1.15
    links.new(grain.outputs["Fac"], vary.inputs["Value"])
    shade = nodes.new("ShaderNodeMix")
    shade.data_type = "RGBA"
    shade.blend_type = "MULTIPLY"
    shade.inputs["Factor"].default_value = 1.0
    links.new(tint.outputs["Color"], shade.inputs["A"])
    links.new(vary.outputs["Result"], shade.inputs["B"])
    links.new(shade.outputs["Result"], bsdf.inputs["Base Color"])
    mat["team"] = 0
    return mat


def soil_material(name, light, dark, roughness=0.92, scale=11.0):
    """Turned earth: clods in two tones, with relief."""
    mat = bpy.data.materials.get(name)
    if mat:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    nodes, links = nt.nodes, nt.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = roughness
    coord = nodes.new("ShaderNodeTexCoord")
    clods = nodes.new("ShaderNodeTexNoise")
    clods.inputs["Scale"].default_value = scale
    clods.inputs["Detail"].default_value = 8.0
    clods.inputs["Roughness"].default_value = 0.65
    links.new(coord.outputs["Object"], clods.inputs["Vector"])
    ramp = nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position = 0.35
    ramp.color_ramp.elements[0].color = (*dark, 1.0)
    ramp.color_ramp.elements[1].position = 0.68
    ramp.color_ramp.elements[1].color = (*light, 1.0)
    links.new(clods.outputs["Fac"], ramp.inputs["Fac"])
    links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])
    crumbs = nodes.new("ShaderNodeTexNoise")
    crumbs.inputs["Scale"].default_value = scale * 5.0
    crumbs.inputs["Detail"].default_value = 4.0
    links.new(coord.outputs["Object"], crumbs.inputs["Vector"])
    relief = nodes.new("ShaderNodeMath")
    relief.operation = "ADD"
    links.new(clods.outputs["Fac"], relief.inputs[0])
    links.new(crumbs.outputs["Fac"], relief.inputs[1])
    bump = nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.7
    bump.inputs["Distance"].default_value = 0.02
    links.new(relief.outputs[0], bump.inputs["Height"])
    links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    mat["team"] = 0
    return mat


def paddy_water():
    """Shallow, still water over mud: dark, glossy, faintly rippled, so it
    mirrors the sky."""
    mat = bpy.data.materials.get("paddy_water")
    if mat:
        return mat
    mat = bpy.data.materials.new("paddy_water")
    mat.use_nodes = True
    nt = mat.node_tree
    nodes, links = nt.nodes, nt.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (0.09, 0.1, 0.08, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.07
    if "Specular IOR Level" in bsdf.inputs:
        bsdf.inputs["Specular IOR Level"].default_value = 0.6
    coord = nodes.new("ShaderNodeTexCoord")
    ripples = nodes.new("ShaderNodeTexNoise")
    ripples.inputs["Scale"].default_value = 18.0
    ripples.inputs["Detail"].default_value = 2.0
    links.new(coord.outputs["Object"], ripples.inputs["Vector"])
    bump = nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.12
    bump.inputs["Distance"].default_value = 0.01
    links.new(ripples.outputs["Fac"], bump.inputs["Height"])
    links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    mat["team"] = 0
    return mat


# -----------------------------------------------------------------------------
# Geometry
# -----------------------------------------------------------------------------


def _vary(rng, colour, spread=0.12):
    """`colour` a little lighter or darker, and a touch warmer or cooler."""
    v = rng.uniform(1.0 - spread, 1.0 + spread)
    warm = rng.uniform(-0.04, 0.04)
    return (colour[0] * v * (1 + warm), colour[1] * v, colour[2] * v * (1 - warm))


def _mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


class Plants:
    """Many small plant parts in one mesh, each face coloured by `tint`."""

    def __init__(self, name):
        self.name = name
        self.bm = bmesh.new()
        self.tint = self.bm.loops.layers.float_color.new("tint")

    def _face(self, verts, tint):
        face = self.bm.faces.new(verts)
        for loop in face.loops:
            loop[self.tint] = (*tint, 1.0)

    def tube(self, points, radii, tint, sides=4):
        """A tube through `points`, `radii` thick at each; a radius of 0
        closes it to a point there."""
        rings = []
        for k, p in enumerate(points):
            ahead = points[min(k + 1, len(points) - 1)]
            behind = points[max(k - 1, 0)]
            t = (ahead - behind).normalized()
            u = t.cross(Vector((0.0, 0.0, 1.0)))
            if u.length < 1e-4:
                u = t.cross(Vector((1.0, 0.0, 0.0)))
            u.normalize()
            v = t.cross(u)
            r = radii[k]
            if r <= 0.0:
                rings.append([self.bm.verts.new(p)])
                continue
            rings.append(
                [
                    self.bm.verts.new(p + (u * math.cos(a) + v * math.sin(a)) * r)
                    for a in (math.tau * i / sides for i in range(sides))
                ]
            )
        for a, b in zip(rings, rings[1:]):
            if len(a) == 1 and len(b) == 1:
                continue
            if len(b) == 1:
                for i in range(len(a)):
                    self._face([a[i], a[(i + 1) % len(a)], b[0]], tint)
            elif len(a) == 1:
                for i in range(len(b)):
                    self._face([a[0], b[(i + 1) % len(b)], b[i]], tint)
            else:
                n = len(a)
                for i in range(n):
                    self._face([a[i], a[(i + 1) % n], b[(i + 1) % n], b[i]], tint)

    def blade(self, base, heading, length, width, rise, droop, tint, segments=4, twist=0.5):
        """A leaf: a ribbon from `base` toward `heading` (radians), rising
        steeply at first (`rise`) and bowing over (`droop`), widest a third
        of the way and pointed at the tip."""
        d = Vector((math.cos(heading), math.sin(heading), 0.0))
        side = Vector((-d.y, d.x, 0.0)) * math.cos(twist) + Vector((0.0, 0.0, 1.0)) * math.sin(twist)
        pairs = []
        for k in range(segments + 1):
            s = k / segments
            p = base + d * (length * s) + Vector((0.0, 0.0, length * (rise * s - droop * s * s)))
            w = width * math.sin(math.pi * (0.18 + 0.82 * s)) if k < segments else 0.0
            pairs.append((self.bm.verts.new(p - side * w), self.bm.verts.new(p + side * w)))
        for (a0, a1), (b0, b1) in zip(pairs, pairs[1:]):
            self._face([a0, a1, b1, b0], tint)

    def spindle(self, base, axis, length, radius, tint, sides=5, rings=5):
        """An ear of grain: a slim spindle from `base` along `axis`."""
        a = axis.normalized()
        points = [base + a * (length * k / rings) for k in range(rings + 1)]
        radii = [radius * math.sin(math.pi * (0.12 + 0.88 * k / rings)) ** 0.6 for k in range(rings)] + [0.0]
        self.tube(points, radii, tint, sides)

    def bead(self, centre, radius, tint):
        """A grape: a little octahedron, rounded enough at this size."""
        c = Vector(centre)
        tips = [c + Vector(v) * radius for v in ((1, 0, 0), (0, 1, 0), (-1, 0, 0), (0, -1, 0))]
        top = c + Vector((0, 0, radius * 1.1))
        bottom = c - Vector((0, 0, radius * 1.1))
        ring = [self.bm.verts.new(p) for p in tips]
        t, b = self.bm.verts.new(top), self.bm.verts.new(bottom)
        for i in range(4):
            self._face([ring[i], ring[(i + 1) % 4], t], tint)
            self._face([ring[(i + 1) % 4], ring[i], b], tint)

    def finish(self, mat=None):
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for poly in mesh.polygons:
            poly.use_smooth = True
        obj = bpy.data.objects.new(self.name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        obj.data.materials.append(mat or crop_material())
        return obj


def _curve(base, lean, height, bow=0.0, points=4):
    """Points up a stalk `height` tall, leaning by `lean` (a horizontal
    vector, per unit of height) more toward the top, and bowing `bow`."""
    out = []
    for k in range(points):
        s = k / (points - 1)
        out.append(base + lean * (height * s * s) + Vector((0.0, 0.0, height * (s - bow * s * s))))
    return out


def furrowed_soil(x0, x1, y0, y1, spacing, depth, mat, z=0.045, seed=0, res=0.015, name="soil"):
    """Ridged earth over a rectangle, a ridge along x every `spacing` from
    y0 (the rows crops stand on), roughened. Returns the height of a ridge
    top."""
    nx = max(2, int((x1 - x0) / res))
    ny = max(2, int((y1 - y0) / res))
    bm = bmesh.new()
    off = Vector((seed * 7.13, seed * 3.31, 0.0))
    grid = []
    for j in range(ny + 1):
        y = y0 + (y1 - y0) * j / ny
        ridge = 0.5 + 0.5 * math.cos(math.tau * (y - y0) / spacing)
        row = []
        for i in range(nx + 1):
            x = x0 + (x1 - x0) * i / nx
            rough = noise.noise(Vector((x * 11.0, y * 11.0, 0.0)) + off)
            row.append(bm.verts.new((x, y, z + depth * ridge**2.2 + 0.005 * rough)))
        grid.append(row)
    for j in range(ny):
        for i in range(nx):
            bm.faces.new((grid[j][i], grid[j][i + 1], grid[j + 1][i + 1], grid[j + 1][i]))
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for poly in mesh.polygons:
        poly.use_smooth = True
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.data.materials.append(mat)
    return z + depth


# -----------------------------------------------------------------------------
# Wheat
# -----------------------------------------------------------------------------


def wheat(plants, rng, base, stage):
    """One wheat plant (a few stalks from one root) at `base`."""
    if stage == "sprouting":
        for _ in range(rng.randint(2, 3)):
            plants.blade(base, rng.uniform(0, math.tau), rng.uniform(0.035, 0.06), 0.0055, rise=rng.uniform(1.6, 2.4), droop=rng.uniform(0.4, 0.9), tint=_vary(rng, SPROUT))
    elif stage == "growing":
        for _ in range(rng.randint(2, 3)):
            h = rng.uniform(0.12, 0.18)
            lean = Vector((rng.uniform(-0.12, 0.12), rng.uniform(-0.12, 0.12), 0.0))
            stalk = _curve(base, lean, h)
            plants.tube(stalk, [0.004, 0.0035, 0.003, 0.0025], _vary(rng, LEAF), sides=4)
            for k in range(3):
                at = base.lerp(stalk[-1], rng.uniform(0.05, 0.55))
                plants.blade(at, rng.uniform(0, math.tau), rng.uniform(0.07, 0.11), 0.0075, rise=rng.uniform(0.7, 1.1), droop=rng.uniform(0.9, 1.4), tint=_vary(rng, LEAF))
            if rng.random() < 0.6:
                plants.spindle(stalk[-1], stalk[-1] - stalk[-2], 0.03, 0.0055, _vary(rng, YOUNG_EAR))
    elif stage == "ripe":
        for _ in range(rng.randint(3, 5)):
            h = rng.uniform(0.22, 0.29)
            lean = WIND * rng.uniform(0.15, 0.35) + Vector((rng.uniform(-0.08, 0.08), rng.uniform(-0.08, 0.08), 0.0))
            stalk = _curve(base, lean, h)
            plants.tube(stalk, [0.0035, 0.003, 0.0027, 0.0024], _vary(rng, STRAW), sides=4)
            axis = (stalk[-1] - stalk[-2]).normalized() + lean * 0.6 - Vector((0.0, 0.0, rng.uniform(0.0, 0.35)))
            plants.spindle(stalk[-1], axis, rng.uniform(0.05, 0.06), 0.008, _vary(rng, EAR, 0.15))
            if rng.random() < 0.7:
                at = base.lerp(stalk[-1], rng.uniform(0.1, 0.4))
                plants.blade(at, rng.uniform(0, math.tau), rng.uniform(0.05, 0.08), 0.005, rise=0.5, droop=1.3, tint=_vary(rng, DRY_LEAF))
    elif stage == "harvested":
        for _ in range(rng.randint(3, 5)):
            h = rng.uniform(0.014, 0.034)
            tip = base + Vector((rng.uniform(-0.006, 0.006), rng.uniform(-0.006, 0.006), h))
            plants.tube([base, tip], [0.0032, 0.003], _vary(rng, STUBBLE), sides=4)
        if rng.random() < 0.12:
            # Straw left lying.
            a = rng.uniform(0, math.tau)
            d = Vector((math.cos(a), math.sin(a), 0.0)) * rng.uniform(0.05, 0.1)
            lift = Vector((0.0, 0.0, 0.004))
            plants.tube([base + lift, base + d * 0.5 + lift, base + d + lift], [0.0025, 0.0025, 0.002], _vary(rng, STUBBLE), sides=3)


def sheaf(plants, rng, foot, lean, height=0.24, stalks=22):
    """A sheaf of cut wheat stood on its butt end: stalks bound at about
    two thirds of their height, ears at the top, leaning by `lean`."""
    tie = foot + lean * (height * 0.62) + Vector((0.0, 0.0, height * 0.62))
    top = foot + lean * height + Vector((0.0, 0.0, height))
    for _ in range(stalks):
        a, r = rng.uniform(0, math.tau), rng.uniform(0.0, 0.032)
        spread = Vector((math.cos(a), math.sin(a), 0.0))
        bottom = foot + spread * r
        bind = tie + spread * (r * 0.3)
        end = top + spread * (r * 0.8) + Vector((rng.uniform(-0.01, 0.01), rng.uniform(-0.01, 0.01), rng.uniform(-0.02, 0.01)))
        plants.tube([bottom, bind, end], [0.0028, 0.0026, 0.0022], _vary(rng, STRAW, 0.1), sides=3)
        plants.spindle(end, (end - bind).normalized() + spread * 0.5, 0.038, 0.0062, _vary(rng, EAR, 0.15))
    ring = [tie + Vector((math.cos(a) * 0.012, math.sin(a) * 0.012, 0.0)) for a in (math.tau * i / 8 for i in range(9))]
    plants.tube(ring, [0.004] * len(ring), BAND, sides=4)


def stook(plants, rng, x, y, z, sheaves=6):
    """Sheaves leaned together in a ring to dry."""
    centre = Vector((x, y, z))
    turn = rng.uniform(0, math.tau)
    for k in range(sheaves):
        a = turn + math.tau * k / sheaves
        out = Vector((math.cos(a), math.sin(a), 0.0))
        sheaf(plants, rng, centre + out * 0.075, -out * 0.28)


def wheat_field(stage, x0, x1, y0, y1, seed, soil, spacing=0.15, step=0.028, stooks=()):
    """Furrowed earth with rows of wheat along x, every `spacing` from y0,
    in `stage`; at harvest, stooks at `stooks` (x, y)."""
    rng = random.Random(seed)
    top = furrowed_soil(x0, x1, y0, y1, spacing, 0.04 if stage == "tilled" else 0.022, soil, seed=seed)
    if stage == "tilled":
        return
    plants = Plants(f"wheat_{stage}")
    if stage == "ripe":
        step *= 0.85
    y = y0
    while y <= y1 + 1e-6:
        x = x0 + rng.uniform(0.0, step)
        while x <= x1:
            base = Vector((x + rng.uniform(-0.008, 0.008), y + rng.uniform(-0.02, 0.02), top - 0.004))
            wheat(plants, rng, base, stage)
            x += step * rng.uniform(0.75, 1.25)
        y += spacing
    if stage == "harvested":
        for sx, sy in stooks:
            stook(plants, rng, sx, sy, top - 0.004)
    plants.finish()


# -----------------------------------------------------------------------------
# Rice
# -----------------------------------------------------------------------------


def rice_hill(plants, rng, base, stage):
    """One hill of rice: a tuft of blades from one spot."""
    if stage == "sprouting":
        for _ in range(rng.randint(5, 7)):
            plants.blade(base, rng.uniform(0, math.tau), rng.uniform(0.04, 0.06), 0.0045, rise=rng.uniform(2.4, 3.2), droop=rng.uniform(0.6, 1.0), tint=_vary(rng, SPROUT))
    elif stage == "growing":
        for _ in range(rng.randint(12, 16)):
            plants.blade(base, rng.uniform(0, math.tau), rng.uniform(0.12, 0.17), 0.0055, rise=rng.uniform(1.8, 2.5), droop=rng.uniform(1.0, 1.6), tint=_vary(rng, RICE_LEAF))
    elif stage == "ripe":
        for _ in range(rng.randint(10, 13)):
            colour = _mix(RICE_LEAF, RICE_RIPE_LEAF, rng.uniform(0.4, 0.95))
            plants.blade(base, rng.uniform(0, math.tau), rng.uniform(0.14, 0.18), 0.005, rise=rng.uniform(1.8, 2.4), droop=rng.uniform(1.2, 1.8), tint=_vary(rng, colour))
        for _ in range(rng.randint(5, 7)):
            # A panicle: up, then bowed over under its grain.
            a = rng.uniform(0, math.tau)
            out = Vector((math.cos(a), math.sin(a), 0.0))
            h = rng.uniform(0.15, 0.19)
            stem = [base, base + out * 0.02 + Vector((0, 0, h * 0.6)), base + out * 0.05 + Vector((0, 0, h)), base + out * 0.1 + Vector((0, 0, h * 0.85))]
            plants.tube(stem, [0.0022, 0.002, 0.0018, 0.0], _vary(rng, RICE_RIPE_LEAF), sides=3)
            for k in range(6):
                s = 0.45 + 0.55 * k / 5
                at = stem[2].lerp(stem[3], s) if s > 0.5 else stem[1].lerp(stem[2], s * 2)
                side = Vector((-out.y, out.x, 0.0)) * (0.006 if k % 2 else -0.006)
                plants.spindle(at + side, out + Vector((0, 0, -0.8)), 0.012, 0.0035, _vary(rng, RICE_GRAIN, 0.15), sides=4, rings=3)
    elif stage == "harvested":
        for _ in range(rng.randint(5, 8)):
            off = Vector((rng.uniform(-0.012, 0.012), rng.uniform(-0.012, 0.012), 0.0))
            h = rng.uniform(0.018, 0.03)
            plants.tube([base + off, base + off * 1.4 + Vector((0, 0, h))], [0.0026, 0.0024], _vary(rng, STUBBLE), sides=3)


def paddy(plants, rng, cx, cy, half, z, stage, step=0.11):
    """Rice hills on a grid over a paddy `half` across either way."""
    if stage == "tilled":
        return
    n = int(2 * half / step)
    for i in range(n):
        for j in range(n):
            x = cx - half + step * (i + 0.5) + rng.uniform(-0.01, 0.01)
            y = cy - half + step * (j + 0.5) + rng.uniform(-0.01, 0.01)
            rice_hill(plants, rng, Vector((x, y, z)), stage)


def rice_sheaf(plants, rng, x, y, z, length=0.17):
    """A bundle of cut rice hung over a drying pole at height z, its two
    halves hanging down either side."""
    for side in (-1, 1):
        for _ in range(9):
            dx = rng.uniform(-0.03, 0.03)
            top = Vector((x + dx, y, z + 0.008))
            hang = Vector((x + dx * 1.2, y + side * rng.uniform(0.02, 0.035), z - length * rng.uniform(0.8, 1.0)))
            mid = top.lerp(hang, 0.4) + Vector((0, side * 0.012, 0))
            plants.tube([top, mid, hang], [0.003, 0.003, 0.0025], _vary(rng, RICE_RIPE_LEAF, 0.1), sides=3)
            if side > 0:
                plants.spindle(hang, Vector((0, 0.3, -1)), 0.03, 0.006, _vary(rng, RICE_GRAIN, 0.15))


# -----------------------------------------------------------------------------
# Vines
# -----------------------------------------------------------------------------


def vine_row(plants, leaf_cards, rng, x0, x1, y, z, stage, height=0.3):
    """Grapevines trained along a wire `height` up between x0 and x1: a
    gnarled trunk every so often, cordons along the wire, and by stage
    bare wood, budding leaves, a full hedge of leaf, grapes, then autumn
    yellow."""
    import flora

    step = 0.2
    x = x0 + 0.05
    while x < x1:
        base = Vector((x, y, z))
        trunk = [base, base + Vector((0.01, 0.005, height * 0.5)), base + Vector((-0.005, 0.0, height * 0.9)), base + Vector((0.0, 0.0, height))]
        plants.tube(trunk, [0.012, 0.01, 0.009, 0.008], _vary(rng, VINE_WOOD), sides=5)
        for d in (-1, 1):
            arm = [trunk[-1], trunk[-1] + Vector((d * 0.05, 0.0, 0.01)), trunk[-1] + Vector((d * 0.1, 0.0, 0.0))]
            plants.tube(arm, [0.007, 0.006, 0.004], _vary(rng, VINE_WOOD), sides=4)
        x += step
    if stage == "tilled":
        return
    # Leaf cards along the wire, a hedge by midsummer. They must stay
    # several pixels across in the sprite, or dithering loses them.
    leaves = {"sprouting": 90, "growing": 380, "ripe": 400, "harvested": 340}[stage]
    size = 0.042 if stage == "sprouting" else 0.065
    for _ in range(int(leaves * (x1 - x0))):
        lx = rng.uniform(x0, x1)
        centre = Vector((lx, y + rng.uniform(-0.07, 0.07), z + height + rng.uniform(-0.12, 0.08)))
        normal = Vector((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(0.2, 1.0))).normalized()
        across = normal.cross(Vector((0.0, 0.0, 1.0)))
        if across.length < 1e-3:
            across = Vector((1.0, 0.0, 0.0))
        across = across.normalized() * size
        along = normal.cross(across).normalized() * size
        depth = rng.uniform(0.0, 1.0)
        tint = flora._tint(rng, depth * 0.6)
        if stage == "harvested":
            tint = _mix(tint, (2.4, 1.4, 0.3), rng.uniform(0.45, 0.85))
        leaf_cards.card(centre, across, along, tint)
    if stage == "ripe":
        for _ in range(int(14 * (x1 - x0))):
            bx = rng.uniform(x0 + 0.03, x1 - 0.03)
            top = Vector((bx, y + rng.choice((-1, 1)) * rng.uniform(0.07, 0.09), z + height - 0.08))
            for k in range(20):
                layer = k // 5
                a = rng.uniform(0, math.tau)
                r = 0.02 * (1.0 - layer * 0.22)
                plants.bead(top + Vector((math.cos(a) * r, math.sin(a) * r, -layer * 0.018)), 0.011, _vary(rng, GRAPE, 0.2))


# -----------------------------------------------------------------------------
# Trees
# -----------------------------------------------------------------------------


def olive_tree(x, y, seed=0):
    """A small olive: a short, twisting trunk splitting into leaning limbs
    under clumps of narrow, silvery grey-green leaves."""
    import flora

    rng = random.Random(seed)
    bark = flora.bark("olive_bark", (0.33, 0.3, 0.25), (0.13, 0.11, 0.09), scale=9.0)
    base = Vector((x, y, 0.04))
    fork = base + Vector((0.04, -0.03, 0.24))
    flora.limb(tuple(base), fork - base, (fork - base).length, 0.05, 0.034, bark)
    tips = []
    turn = rng.uniform(0, math.tau)
    for k in range(3):
        a = turn + math.tau * k / 3 + rng.uniform(-0.3, 0.3)
        d = Vector((math.cos(a) * 0.65, math.sin(a) * 0.65, 1.0)).normalized()
        length = rng.uniform(0.22, 0.3)
        flora.limb(tuple(fork), d, length, 0.028, 0.012, bark)
        tips.append(fork + d * length)
    cards = flora.Cards(f"olive_leaves_{seed}", flora.leaves("olive_leaf", (0.3, 0.34, 0.2), (0.12, 0.15, 0.08), kind="needle"))
    flora.crown(cards, rng, tuple(fork + Vector((0.0, 0.0, 0.34))), (0.34, 0.34, 0.2), 520, 0.06)
    for tip in tips:
        flora.crown(cards, rng, tuple(tip + Vector((0.0, 0.0, 0.05))), (0.2, 0.2, 0.14), 260, 0.055)
    cards.finish()
