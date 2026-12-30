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

Some farms keep pigs instead (`PIGS`, a look of its own the game gives
some farms for the whole match): the field is a muddy pen with wallows, a
feed trough, a bed of straw and a herd of pigs, some rooting, some lying
down, a sow with her piglets (`pig_pen`). A builder draws it where its crop
would be, and whatever else it grows beside it (vines, rice) as growing
(`crop_stage`).
"""

import math
import random

import bmesh
import bpy
from mathutils import Vector, noise

import kit

STAGES = ("tilled", "sprouting", "growing", "ripe", "harvested")
# A farm that keeps pigs: not a stage of the season, the same all year.
PIGS = "pigs"


def crop_stage(stage):
    """The stage a farm's other crops are drawn at: as they are, or growing
    beside a pig pen."""
    return "growing" if stage == PIGS else stage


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
# Pigs: pink, pale, ginger and black coats, and the mud on their trotters.
PIG_COATS = ((0.78, 0.4, 0.36), (0.86, 0.58, 0.5), (0.4, 0.16, 0.07), (0.05, 0.042, 0.04))
SNOUT = (0.62, 0.27, 0.25)
MUD = (0.12, 0.085, 0.05)
TROUGH_WOOD = (0.25, 0.16, 0.09)
STY_WOOD = (0.2, 0.13, 0.075)
STY_ROOF = (0.16, 0.12, 0.08)
DOORWAY = (0.02, 0.015, 0.01)
# Pigs are drawn this much bigger than life beside the citizens, to read.
PIG_SIZE = 1.35
FEED = (0.55, 0.4, 0.17)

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

    def slab(self, centre, size, heading, tint):
        """A box `size` (along, across, up) on `centre` (its bottom middle),
        turned to `heading`."""
        c = Vector(centre)
        d = Vector((math.cos(heading), math.sin(heading), 0.0))
        s = Vector((-d.y, d.x, 0.0))
        a, b, h = size[0] / 2, size[1] / 2, size[2]
        v = [self.bm.verts.new(c + d * (a * i) + s * (b * j) + Vector((0, 0, h * k))) for k in (0, 1) for i in (-1, 1) for j in (-1, 1)]
        for q in ((0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)):
            self._face([v[i] for i in q], tint)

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


# -----------------------------------------------------------------------------
# Pigs
# -----------------------------------------------------------------------------


def pig(plants, x, y, heading, coat, size=1.0, pose="stand", seed=0, z=0.0):
    """A pig at (x, y) facing `heading`: a round barrel of a body on short
    legs, a head that tapers to a flat snout, flopped ears and a curled
    tail. `pose` is `stand`, `root` (snout in the mud), `feed` (at the
    trough) or `lie` (flat out on its side, legs out). Return its joints
    and vertex ranges for activity.py. All the pen shares this one mesh."""
    rng = random.Random(seed)
    size *= PIG_SIZE
    d = Vector((math.cos(heading), math.sin(heading), 0.0))
    s = Vector((-d.y, d.x, 0.0))
    base = Vector((x, y, z))
    coat = _vary(rng, coat, 0.06)
    lying = pose == "lie"
    length, r = 0.27 * size, 0.068 * size
    leg = 0.0 if lying else 0.05 * size
    zc = 0.055 * size if lying else leg + r * 0.9
    roll = 0.035 * size if lying else 0.0  # a lying pig's back is off to one side

    def at(along, across, up):
        return base + d * along + s * (across + (roll if up > zc * 0.5 else 0.0)) + Vector((0.0, 0.0, up))

    # The body: round in the middle, blunt at both ends, the shoulders a
    # little higher than the rump.
    body = len(plants.bm.verts)
    rings = 9
    points, radii = [], []
    for k in range(rings + 1):
        t = -1.0 + 2.0 * k / rings
        points.append(at(t * length / 2, 0.0, zc + 0.008 * size * t))
        radii.append(r * max(0.0, 1.0 - t * t) ** 0.42 * (1.0 + 0.06 * t))
    radii[0] = radii[-1] = 0.0
    plants.tube(points, radii, coat, sides=10)
    # The head: down and forward from the shoulders to a flat snout.
    front = length / 2 - 0.02 * size
    drop = 0.08 * size if pose in ("root", "feed") else (0.0 if lying else 0.018 * size)
    hz = zc + (0.0 if lying else 0.012 * size)
    head = [
        at(front - 0.03 * size, 0.0, hz),
        at(front + 0.02 * size, 0.0, hz - drop * 0.35),
        at(front + 0.06 * size, 0.0, hz - drop * 0.75),
        at(front + 0.095 * size, 0.0, hz - drop),
        at(front + 0.1 * size, 0.0, hz - drop),
    ]
    skull = len(plants.bm.verts)
    plants.tube(head, [0.055 * size, 0.05 * size, 0.036 * size, 0.024 * size, 0.0], coat, sides=8)
    tip = head[3]
    toward = (head[4] - head[2]).normalized()
    plants.tube([tip - toward * 0.004 * size, tip + toward * 0.006 * size, tip + toward * 0.0062 * size], [0.025 * size, 0.024 * size, 0.0], _vary(rng, SNOUT, 0.05), sides=8)
    # Ears flopped forward over the eyes.
    ears = []
    for side in (-1, 1):
        ears.append(len(plants.bm.verts))
        root = head[1] + s * (side * 0.03 * size) + Vector((0, 0, 0.03 * size))
        plants.blade(root, heading + side * 0.55, 0.05 * size, 0.018 * size, rise=0.9, droop=2.2, tint=_vary(rng, coat, 0.04), segments=3, twist=0.2)
    # Legs: short, muddy at the trotters; a lying pig's stick out sideways.
    legs = len(plants.bm.verts)
    for along in (-0.085, 0.08):
        for side in (-1, 1):
            if lying:
                if side < 0:
                    continue
                top = at(along * size, -0.02 * size, zc - 0.01 * size)
                foot = top + s * (-0.1 * size) + d * (0.02 * size * (1 if along > 0 else -1)) + Vector((0, 0, -0.035 * size))
                plants.tube([top, top.lerp(foot, 0.6), foot], [0.016 * size, 0.013 * size, 0.011 * size], coat, sides=5)
                plants.tube([top.lerp(foot, 0.75), foot], [0.012 * size, 0.011 * size], MUD, sides=5)
            else:
                top = at(along * size, side * 0.035 * size, zc - r * 0.4)
                knee = at(along * size, side * 0.036 * size, leg * 0.45)
                foot = at(along * size, side * 0.037 * size, 0.004)
                plants.tube([top, knee], [0.019 * size, 0.015 * size], coat, sides=5)
                plants.tube([knee, foot], [0.015 * size, 0.012 * size], MUD, sides=5)
    # A curled tail.
    curl = len(plants.bm.verts)
    tail = []
    for k in range(6):
        a = k * 1.3
        tail.append(at(-length / 2 - 0.004 * size + 0.008 * size * math.sin(a), 0.008 * size * math.cos(a), zc + 0.025 * size + 0.004 * size * k))
    plants.tube(tail, [0.0045 * size] * 5 + [0.0], coat, sides=4)
    return dict(
        parts=[body, skull, *ears, legs, curl, len(plants.bm.verts)],
        neck=tuple(head[0]), heading=heading, size=size, z=z, seed=seed, pose=pose,
        nose=tuple(tip + toward * (0.006 * size)),
        brow=tuple(head[1].lerp(head[2], 0.48) + Vector((0, 0, 0.014 * size))),
    )


def pen_mud():
    """A pig pen's floor: churned, wet earth."""
    return soil_material("pen_mud", (0.2, 0.12, 0.06), (0.06, 0.04, 0.022), roughness=0.55, scale=14.0)


def wallow_water():
    """A wallow: shallow brown water over mud, glossy."""
    mat = bpy.data.materials.get("wallow")
    if mat:
        return mat
    mat = paddy_water().copy()
    mat.name = "wallow"
    mat.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.11, 0.075, 0.04, 1.0)
    return mat


def _disc(name, x, y, rx, ry, z, mat, seed=0):
    """A flat, wobbly ellipse at height z."""
    bm = bmesh.new()
    n = 20
    centre = bm.verts.new((x, y, z))
    ring = []
    for k in range(n):
        a = math.tau * k / n
        wob = 1.0 + 0.12 * noise.noise(Vector((math.cos(a) * 2.0, math.sin(a) * 2.0, seed * 1.7)))
        ring.append(bm.verts.new((x + rx * wob * math.cos(a), y + ry * wob * math.sin(a), z)))
    for k in range(n):
        bm.faces.new((centre, ring[k], ring[(k + 1) % n]))
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.data.materials.append(mat)
    return obj


# Where the sim stands a farm's two workers (`work_spot`): no pig there.
_WORKERS = ((-1.0, 0.65), (0.55, -1.0))


def pig_pen(x0, x1, y0, y1, seed, clear=(), pigs=10, workers=_WORKERS, z=0.045):
    """A pig pen over the rectangle: trampled mud with a wallow or two, a
    low plank sty at the back, a feed trough and a bed of straw, and `pigs` pigs among them (a sow among
    them suckling piglets), kept off `clear` ((x0, x1, y0, y1) rectangles
    where the farm's own things stand) and the workers' spots, its floor at
    height `z`."""
    rng = random.Random(seed)
    furrowed_soil(x0, x1, y0, y1, 0.6, 0.006, pen_mud(), z=z, seed=seed, res=0.03, name="pen_floor")
    dz = z - 0.045
    w, h = x1 - x0, y1 - y0
    taken = [(cx, cy, 0.26) for cx, cy in workers] + [((a + b) / 2, (c + e) / 2, 0.0) for a, b, c, e in clear]

    def free(x, y, r):
        if not (x0 + r <= x <= x1 - r and y0 + r <= y <= y1 - r):
            return False
        if any(a - r <= x <= b + r and c - r <= y <= e + r for a, b, c, e in clear):
            return False
        return all(math.hypot(x - tx, y - ty) >= r + tr for tx, ty, tr in taken)

    def place(r, tries=400):
        for _ in range(tries):
            x, y = rng.uniform(x0, x1), rng.uniform(y0, y1)
            if free(x, y, r):
                taken.append((x, y, r))
                return x, y
        return None

    plants = Plants("pigs")
    herd = []

    def animal(*args, **kwargs):
        herd.append(pig(plants, *args, z=dz, **kwargs))

    # The sty, in the back corner (toward +x, +y, behind everything else).
    sx, sy = x1 - 0.3, y1 - 0.26
    if free(sx, sy, 0.0) and w > 1.2 and h > 1.0:
        a = math.pi  # its doorway toward -x
        plants.slab((sx, sy, 0.04 + dz), (0.44, 0.36, 0.2), a, STY_WOOD)
        plants.slab((sx - 0.225, sy, 0.04 + dz), (0.012, 0.14, 0.14), a, DOORWAY)
        for k in range(3):
            # A low roof of planks, pitched front to back.
            plants.slab((sx + 0.06 - 0.12 * k, sy, 0.24 + dz - 0.012 * k), (0.15, 0.42, 0.018), a, _vary(rng, STY_ROOF, 0.1))
        taken.append((sx, sy, 0.3))
        for k in range(30):
            base = Vector((sx - 0.3 + rng.uniform(-0.06, 0.06), sy + rng.uniform(-0.15, 0.15), 0.05 + dz))
            plants.blade(base, rng.uniform(0, math.tau), rng.uniform(0.04, 0.07), 0.006, rise=0.15, droop=0.2, tint=_vary(rng, STRAW, 0.15), segments=2, twist=1.4)
    # Wallows.
    for k in range(2 if w * h > 2.0 else 1):
        spot = place(0.22)
        if spot:
            _disc(f"wallow_{k}", spot[0], spot[1], rng.uniform(0.17, 0.24), rng.uniform(0.11, 0.16), 0.052 + dz, wallow_water(), seed=seed + k)
            # Someone always lies in the wallow.
            if k == 0:
                animal(*spot, rng.uniform(0, math.tau), PIG_COATS[0], 0.95, "lie", seed=seed + 40)
    # The trough, with feed in it and pigs at it.
    spot = place(0.24)
    if spot:
        tx, ty = spot
        a = rng.choice((0.0, math.pi / 2)) + rng.uniform(-0.15, 0.15)
        length = 0.36
        plants.slab((tx, ty, 0.045 + dz), (length, 0.11, 0.015), a, TROUGH_WOOD)
        for side in (-1, 1):
            plants.slab((tx + side * 0.05 * -math.sin(a), ty + side * 0.05 * math.cos(a), 0.045 + dz), (length, 0.016, 0.07), a, _vary(rng, TROUGH_WOOD, 0.08))
        for end in (-1, 1):
            plants.slab((tx + end * (length / 2) * math.cos(a), ty + end * (length / 2) * math.sin(a), 0.045 + dz), (0.016, 0.11, 0.07), a, TROUGH_WOOD)
        plants.slab((tx, ty, 0.06 + dz), (length - 0.03, 0.08, 0.035), a, FEED)
        for side in (-1, 1):
            # Heads in the trough from either side.
            fx = tx + side * 0.2 * -math.sin(a) + rng.uniform(-0.06, 0.06) * math.cos(a)
            fy = ty + side * 0.2 * math.cos(a) + rng.uniform(-0.06, 0.06) * math.sin(a)
            animal(fx, fy, a - side * math.pi / 2, rng.choice(PIG_COATS[:3]), 1.0, "feed", seed=seed + 50 + side)
            taken.append((fx, fy, 0.14))
    # A bed of straw, with the sow and her litter on it.
    spot = place(0.24)
    if spot:
        bx, by = spot
        for _ in range(140):
            a, r = rng.uniform(0, math.tau), 0.2 * math.sqrt(rng.random())
            base = Vector((bx + r * math.cos(a), by + r * math.sin(a) * 0.8, 0.05 + dz))
            plants.blade(base, rng.uniform(0, math.tau), rng.uniform(0.04, 0.07), 0.006, rise=0.15, droop=0.2, tint=_vary(rng, STRAW, 0.15), segments=2, twist=1.4)
        heading = rng.uniform(0, math.tau)
        animal(bx, by, heading, PIG_COATS[1], 1.1, "lie", seed=seed + 60)
        side = Vector((-math.sin(heading), math.cos(heading), 0.0))
        for k in range(4):
            along = -0.08 + 0.055 * k
            px = bx + math.cos(heading) * along - side.x * 0.1
            py = by + math.sin(heading) * along - side.y * 0.1
            animal(px, py, heading - math.pi / 2 + rng.uniform(-0.3, 0.3), PIG_COATS[1 if k % 2 else 0], 0.45, "root", seed=seed + 70 + k)
    # The rest of the herd about the pen.
    left = max(0, pigs - 5)
    for k in range(left):
        spot = place(0.17)
        if not spot:
            continue
        pose = ("stand", "root", "root", "stand", "lie")[k % 5]
        coat = PIG_COATS[(k * 3 + seed) % len(PIG_COATS)]
        animal(*spot, rng.uniform(0, math.tau), coat, rng.uniform(0.9, 1.05), pose, seed=seed + 80 + k)
    plants.finish()["herd"] = herd
