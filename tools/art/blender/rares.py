"""Rare resource sites: small patches of the map, two tiles square, that a
merchant sets up camp beside (`shared/src/rares.rs`). They never move or
change and nobody owns them, so they carry no team colour.

Each is built at the origin on Z = 0 with everything inside its 2 x 2
footprint (|x|, |y| <= `HALF`), and stays low: mostly under half a tile,
about a tile and a half at most where reeds or trees grow. The camera looks
from -X/-Y, so taller things stand toward +X/+Y and low ones in front.
Every site is told apart at a glance, mostly by colour and shape: a fenced
paddock of horses, white pans, red pods, green-streaked rock, and so on.
`rare_hidden` is what a site looks like before a player's age reveals it:
plain grey rubble, like none of the others.

`RARES` lists them for `render_all.py`: name -> (builder, height, portrait
framing as (look-at target, framed size, camera elevation), or None for
no portrait).
"""

import math
import random

import bmesh
import bpy
from mathutils import Matrix, Vector, noise

import fields
import flora
from kit import box, crag, cylinder, empty, fading_pad, lumpy, paint, ring, sphere, tint
from models import BM, _barrel, _fence, _hay_pile, _paddock_horse, _trough, rod, stretch

HALF = 1.0  # half the site's side, in tiles


# -----------------------------------------------------------------------------
# Materials
# -----------------------------------------------------------------------------


def _mats():
    """The buildings' palette plus the grounds and stuffs of the sites."""
    m = BM()
    m.update(
        {
            "trodden": paint("rare_trodden", (0.15, 0.14, 0.07), (0.09, 0.085, 0.04), scale=5),
            "salt_flat": paint("rare_salt_flat", (0.62, 0.6, 0.54), (0.48, 0.46, 0.41), scale=4),
            "salt": paint("rare_salt", (0.96, 0.96, 0.94), (0.84, 0.85, 0.86), scale=22, roughness=0.4),
            "bund": paint("rare_bund", (0.56, 0.5, 0.41), (0.42, 0.37, 0.29), scale=9),
            "pan_floor": paint("rare_pan_floor", (0.66, 0.64, 0.6), (0.52, 0.5, 0.47), scale=7),
            "brine": paint("rare_brine", (0.52, 0.68, 0.74), (0.42, 0.57, 0.64), scale=3, roughness=0.05),
            "red_soil": paint("rare_red_soil", (0.2, 0.1, 0.05), (0.12, 0.06, 0.03), scale=7),
            "wicker": paint("rare_wicker", (0.68, 0.52, 0.29), (0.46, 0.33, 0.16), scale=34),
            "chili_powder": paint("rare_chili_powder", (0.72, 0.13, 0.06), (0.5, 0.06, 0.03), scale=28),
            "turmeric": paint("rare_turmeric", (0.95, 0.6, 0.08), (0.78, 0.42, 0.04), scale=28),
            "gravel": paint("rare_gravel", (0.14, 0.12, 0.1), (0.08, 0.07, 0.055), scale=9),
            "grey_gravel": paint("rare_grey_gravel", (0.09, 0.088, 0.085), (0.05, 0.05, 0.05), scale=9),
            "dark_gravel": paint("rare_dark_gravel", (0.065, 0.065, 0.075), (0.035, 0.035, 0.04), scale=9),
            "pale_dust": paint("rare_pale_dust", (0.22, 0.21, 0.19), (0.14, 0.135, 0.12), scale=6),
            "mud": paint("rare_mud", (0.13, 0.11, 0.065), (0.08, 0.065, 0.04), scale=6),
            "litter": paint("rare_litter", (0.15, 0.11, 0.06), (0.09, 0.06, 0.03), scale=8),
            "tilled": paint("rare_tilled", (0.21, 0.145, 0.085), (0.13, 0.085, 0.05), scale=9),
            "dry_soil": paint("rare_dry_soil", (0.26, 0.2, 0.12), (0.17, 0.13, 0.075), scale=8),
            "meadow": paint("rare_meadow", (0.1, 0.13, 0.045), (0.06, 0.08, 0.03), scale=6),
            "rust_earth": paint("rare_rust_earth", (0.19, 0.075, 0.035), (0.11, 0.045, 0.02), scale=8),
            "coal_dust": paint("rare_coal_dust", (0.06, 0.055, 0.05), (0.03, 0.03, 0.028), scale=8),
            "sulphur_ground": paint("rare_sulphur_ground", (0.17, 0.16, 0.12), (0.1, 0.095, 0.07), scale=6),
            "dusty": paint("rare_dusty", (0.11, 0.1, 0.09), (0.065, 0.06, 0.055), scale=7),
            "pole": paint("rare_pole", (0.46, 0.34, 0.22), (0.3, 0.21, 0.13), scale=14),
        }
    )
    return m


def _rgba_socket(sockets, name):
    """The colour socket called `name` of a Mix node (it has one per type)."""
    return next(s for s in sockets if s.name == name and s.type == "RGBA")


def _mix_over(mat, factor, colour):
    """Mix `colour` over a `paint` material's base colour by `factor` (a
    socket); returns the mix node."""
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    bsdf = nodes["Principled BSDF"]
    under = bsdf.inputs["Base Color"].links[0].from_socket
    mix = nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    links.new(factor, mix.inputs["Factor"])
    links.new(under, _rgba_socket(mix.inputs, "A"))
    _rgba_socket(mix.inputs, "B").default_value = (*colour, 1.0)
    links.new(_rgba_socket(mix.outputs, "Result"), bsdf.inputs["Base Color"])
    return mix


def _coord(mat):
    return next(n for n in mat.node_tree.nodes if n.bl_idname == "ShaderNodeTexCoord")


def _crusted(name, rock, dark, crust, cover=0.4, scale=4.0, streak=1.0, edge=0.05):
    """Rock (`rock` to `dark`) with patches of a mineral crust: noise in
    object space, stretched up and down by `streak` < 1 so it runs in
    streaks down the faces, covering about `cover` of the surface."""
    mat = paint(name, rock, dark, scale=5)
    if mat.get("crust"):
        return mat
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    mapping = nodes.new("ShaderNodeMapping")
    mapping.inputs["Scale"].default_value = (scale, scale, scale * streak)
    links.new(_coord(mat).outputs["Object"], mapping.inputs["Vector"])
    noise = nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 1.0
    noise.inputs["Detail"].default_value = 6.0
    noise.inputs["Roughness"].default_value = 0.62
    links.new(mapping.outputs["Vector"], noise.inputs["Vector"])
    patch = nodes.new("ShaderNodeMapRange")
    t = 0.5 + (0.5 - cover) * 0.3  # noise mostly spans 0.35..0.65
    patch.inputs["From Min"].default_value = t - edge
    patch.inputs["From Max"].default_value = t + edge
    links.new(noise.outputs["Fac"], patch.inputs["Value"])
    _mix_over(mat, patch.outputs["Result"], crust)
    mat["crust"] = 1
    return mat


def _marble(name, base=(0.86, 0.85, 0.82), vein=(0.44, 0.45, 0.48)):
    """White marble with thin grey veins: lines where twisted noise
    crosses its middle."""
    mat = paint(name, base, tuple(c * 0.92 for c in base), scale=3, roughness=0.38)
    if mat.get("veins"):
        return mat
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    noise = nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 2.2
    noise.inputs["Detail"].default_value = 7.0
    noise.inputs["Distortion"].default_value = 2.5
    links.new(_coord(mat).outputs["Object"], noise.inputs["Vector"])
    off = nodes.new("ShaderNodeMath")
    off.operation = "SUBTRACT"
    off.inputs[1].default_value = 0.5
    links.new(noise.outputs["Fac"], off.inputs[0])
    dist = nodes.new("ShaderNodeMath")
    dist.operation = "ABSOLUTE"
    links.new(off.outputs[0], dist.inputs[0])
    line = nodes.new("ShaderNodeMapRange")
    line.inputs["From Min"].default_value = 0.0
    line.inputs["From Max"].default_value = 0.022
    line.inputs["To Min"].default_value = 0.85
    line.inputs["To Max"].default_value = 0.0
    links.new(dist.outputs[0], line.inputs["Value"])
    _mix_over(mat, line.outputs["Result"], vein)
    mat["veins"] = 1
    return mat


def _seam(name, rock, dark, seam, z0, z1, wobble=0.05):
    """Layered rock with one dark seam from height z0 to z1 (object space:
    the outcrops stand on Z = 0), its edges wandering with noise."""
    mat = paint(name, rock, dark, scale=5)
    if mat.get("seam"):
        return mat
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    coord = _coord(mat)
    split = nodes.new("ShaderNodeSeparateXYZ")
    links.new(coord.outputs["Object"], split.inputs["Vector"])
    noise = nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 6.0
    noise.inputs["Detail"].default_value = 3.0
    links.new(coord.outputs["Object"], noise.inputs["Vector"])
    shift = nodes.new("ShaderNodeMath")
    shift.operation = "MULTIPLY_ADD"
    shift.inputs[1].default_value = 2.0 * wobble
    shift.inputs[2].default_value = -wobble
    links.new(noise.outputs["Fac"], shift.inputs[0])
    z = nodes.new("ShaderNodeMath")
    z.operation = "ADD"
    links.new(split.outputs["Z"], z.inputs[0])
    links.new(shift.outputs[0], z.inputs[1])
    above = nodes.new("ShaderNodeMapRange")
    above.inputs["From Min"].default_value = z0 - 0.008
    above.inputs["From Max"].default_value = z0 + 0.008
    links.new(z.outputs[0], above.inputs["Value"])
    below = nodes.new("ShaderNodeMapRange")
    below.inputs["From Min"].default_value = z1 + 0.008
    below.inputs["From Max"].default_value = z1 - 0.008
    links.new(z.outputs[0], below.inputs["Value"])
    band = nodes.new("ShaderNodeMath")
    band.operation = "MULTIPLY"
    links.new(above.outputs["Result"], band.inputs[0])
    links.new(below.outputs["Result"], band.inputs[1])
    _mix_over(mat, band.outputs[0], seam)
    bsdf = nodes["Principled BSDF"]
    # The coal is glossier than the rock round it.
    rough = nodes.new("ShaderNodeMapRange")
    rough.inputs["To Min"].default_value = 0.85
    rough.inputs["To Max"].default_value = 0.35
    links.new(band.outputs[0], rough.inputs["Value"])
    links.new(rough.outputs["Result"], bsdf.inputs["Roughness"])
    mat["seam"] = 1
    return mat


def _tinted(name, roughness=0.6, metallic=0.0, grain=70.0, spread=(0.84, 1.1), glow=0.0, coat=0.0, stretch=(1.0, 1.0, 1.0), bump=0.0):
    """One material for many small parts, each coloured by its `tint`
    attribute (see `Batch`), streaked finely so nothing reads as plastic,
    seen from both sides. `glow` adds a little of the colour as emission
    (crystals stay bright in shade). `stretch` scales the noise per axis
    (below 1 draws it out into streaks, like fur lying one way) and `bump`
    raises it into relief."""
    mat = bpy.data.materials.get(name)
    if mat:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    mat.use_backface_culling = False
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = roughness
    bsdf.inputs["Metallic"].default_value = metallic
    attr = nodes.new("ShaderNodeAttribute")
    attr.attribute_name = "tint"
    coord = nodes.new("ShaderNodeTexCoord")
    mapping = nodes.new("ShaderNodeMapping")
    mapping.inputs["Scale"].default_value = stretch
    links.new(coord.outputs["Object"], mapping.inputs["Vector"])
    noise = nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = grain
    noise.inputs["Detail"].default_value = 3.0
    links.new(mapping.outputs["Vector"], noise.inputs["Vector"])
    if bump > 0.0:
        relief = nodes.new("ShaderNodeBump")
        relief.inputs["Strength"].default_value = bump
        relief.inputs["Distance"].default_value = 0.01
        links.new(noise.outputs["Fac"], relief.inputs["Height"])
        links.new(relief.outputs["Normal"], bsdf.inputs["Normal"])
    vary = nodes.new("ShaderNodeMapRange")
    vary.inputs["To Min"].default_value = spread[0]
    vary.inputs["To Max"].default_value = spread[1]
    links.new(noise.outputs["Fac"], vary.inputs["Value"])
    shade = nodes.new("ShaderNodeMix")
    shade.data_type = "RGBA"
    shade.blend_type = "MULTIPLY"
    shade.inputs["Factor"].default_value = 1.0
    links.new(attr.outputs["Color"], _rgba_socket(shade.inputs, "A"))
    links.new(vary.outputs["Result"], _rgba_socket(shade.inputs, "B"))
    colour = _rgba_socket(shade.outputs, "Result")
    links.new(colour, bsdf.inputs["Base Color"])
    if glow > 0.0 and "Emission Color" in bsdf.inputs:
        links.new(colour, bsdf.inputs["Emission Color"])
        bsdf.inputs["Emission Strength"].default_value = glow
    if coat > 0.0 and "Coat Weight" in bsdf.inputs:
        bsdf.inputs["Coat Weight"].default_value = coat
    mat["team"] = 0
    return mat


# -----------------------------------------------------------------------------
# Geometry
# -----------------------------------------------------------------------------


class Batch(fields.Plants):
    """Many small parts in one mesh, each coloured by its `tint`: the
    plants' tubes, blades and beads, plus round or angular lumps and
    crystal prisms."""

    def _paint(self, faces, tint):
        for f in faces:
            for loop in f.loops:
                loop[self.tint] = (*tint, 1.0)

    def blob(self, centre, radius, tint, scale=(1.0, 1.0, 1.0), subdiv=1, jitter=0.0, rng=None, turn=0.0, tilt=(0.0, 0.0), ground=True):
        """A lump: an icosphere, stretched by `scale`, turned `turn` about Z
        (and tipped by `tilt` about X and Y), its points pushed about by
        `jitter` of its radius for a broken, angular look. With `ground`,
        nothing goes below Z = 0 (the game's ground hides it)."""
        m = (
            Matrix.Translation(Vector(centre))
            @ Matrix.Rotation(turn, 4, "Z")
            @ Matrix.Rotation(tilt[1], 4, "Y")
            @ Matrix.Rotation(tilt[0], 4, "X")
            @ Matrix.Diagonal((*scale, 1.0))
        )
        made = bmesh.ops.create_icosphere(self.bm, subdivisions=subdiv, radius=radius, matrix=m)
        verts = made["verts"]
        if jitter > 0.0:
            rng = rng or random.Random(0)
            for v in verts:
                v.co += Vector((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-1, 1))) * (jitter * radius)
        if ground:
            for v in verts:
                v.co.z = max(v.co.z, 0.0)
        self._paint({f for v in verts for f in v.link_faces}, tint)

    def prism(self, base, axis, length, radius, tint, sides=6, tip=0.28, spin=0.0):
        """A crystal: a six-sided prism from `base` along `axis`, a little
        narrower at its foot, ending in a point (the last `tip` of it)."""
        a = Vector(axis).normalized()
        u = a.cross(Vector((0.0, 0.0, 1.0)))
        if u.length < 1e-3:
            u = a.cross(Vector((1.0, 0.0, 0.0)))
        u.normalize()
        v = a.cross(u)
        b = Vector(base)

        def loop(d, r):
            return [
                self.bm.verts.new(b + a * d + (u * math.cos(spin + math.tau * i / sides) + v * math.sin(spin + math.tau * i / sides)) * r)
                for i in range(sides)
            ]

        foot = loop(0.0, radius * 0.8)
        shoulder = loop(length * (1.0 - tip), radius)
        apex = self.bm.verts.new(b + a * length)
        for i in range(sides):
            j = (i + 1) % sides
            self._face([foot[i], foot[j], shoulder[j], shoulder[i]], tint)
            self._face([shoulder[i], shoulder[j], apex], tint)
        self._face(list(reversed(foot)), tint)

    def slab(self, outline, z0, z1, tint):
        """A flat solid: the polygon `outline` [(x, y)] from z0 up to z1."""
        lo = [self.bm.verts.new((x, y, z0)) for x, y in outline]
        hi = [self.bm.verts.new((x, y, z1)) for x, y in outline]
        n = len(outline)
        for i in range(n):
            j = (i + 1) % n
            self._face([lo[i], lo[j], hi[j], hi[i]], tint)
        self._face(list(reversed(lo)), tint)
        self._face(hi, tint)

    def pelt(self, outline, z, thick, bulge, tint, res=0.014, seed=0):
        """A pelt lying in the XY plane: a thin slab of `outline`, its top
        swelling softly by up to `bulge` away from the edge, unevenly."""
        self.slab(outline, z, z + thick, tint)
        xs, ys = [p[0] for p in outline], [p[1] for p in outline]
        cx, cy = sum(xs) / len(xs), sum(ys) / len(ys)
        inner = [(cx + (x - cx) * 0.96, cy + (y - cy) * 0.96) for x, y in outline]
        x0, y0 = min(xs), min(ys)
        nx, ny = int((max(xs) - x0) / res) + 1, int((max(ys) - y0) / res) + 1
        verts = {}

        def vert(i, j):
            if (i, j) not in verts:
                x, y = x0 + i * res, y0 + j * res
                d = min(math.hypot(x - px, y - py) for px, py in outline)
                lift = bulge * min(1.0, d / 0.07) ** 0.7 * (0.8 + 0.4 * noise.noise(Vector((x * 12.0 + seed, y * 12.0, 0.0))))
                verts[(i, j)] = self.bm.verts.new((x, y, z + thick + lift))
            return verts[(i, j)]

        for i in range(nx):
            for j in range(ny):
                cell = ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))
                if all(_inside(inner, x0 + a * res, y0 + b * res) for a, b in cell):
                    self._face([vert(a, b) for a, b in cell], tint)

    def done(self, mat, smooth=True):
        """The mesh, its normals made consistent, in `mat`."""
        if not self.bm.faces:
            self.bm.free()
            return None
        bmesh.ops.recalc_face_normals(self.bm, faces=self.bm.faces)
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for poly in mesh.polygons:
            poly.use_smooth = smooth
        obj = bpy.data.objects.new(self.name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        obj.data.materials.append(mat)
        return obj


def _inside(polygon, x, y):
    """Whether (x, y) is inside `polygon` [(x, y)] (even-odd rule)."""
    hit = False
    for (x0, y0), (x1, y1) in zip(polygon, polygon[1:] + polygon[:1]):
        if (y0 > y) != (y1 > y) and x < (x1 - x0) * (y - y0) / (y1 - y0) + x0:
            hit = not hit
    return hit


def _vary(rng, colour, spread=0.1):
    """`colour` a little lighter or darker, a touch warmer or cooler."""
    v = rng.uniform(1.0 - spread, 1.0 + spread)
    warm = rng.uniform(-0.04, 0.04)
    return (colour[0] * v * (1 + warm), colour[1] * v, colour[2] * v * (1 - warm))


def _pad(mat, half=0.95, fade=0.35, opacity=0.8, round_=False, at=(0.0, 0.0), z=0.006, name="site"):
    """The site's own ground, fading out raggedly inside its footprint."""
    pad = fading_pad(half, half, mat, fade=fade, opacity=opacity, round_=round_, z=z, name=name)
    pad.location.x, pad.location.y = at
    return pad


def _outcrop(spots, mats, seed, sides=9, rings=5, gullies=2):
    """Low faceted rocks: (x, y, base radius, height, profile) each, in
    `mats` (rock, second rock, crevice, top) as `kit.crag` takes them."""
    rng = random.Random(seed)
    for i, (x, y, r, h, profile) in enumerate(spots):
        lean = (rng.uniform(-0.04, 0.04), rng.uniform(-0.04, 0.04))
        crag(r, h, (x, y, 0.0), mats, seed=seed + i, sides=sides, rings=rings, profile=profile, lean=lean, snow=1.0, gullies=gullies)


def _scatter(rng, count, inside=0.88, avoid=(), clear=0.0):
    """`count` random points in the footprint, at least `clear` from every
    point in `avoid`."""
    out = []
    while len(out) < count:
        p = (rng.uniform(-inside, inside), rng.uniform(-inside, inside))
        if all(math.hypot(p[0] - a[0], p[1] - a[1]) >= clear for a in avoid):
            out.append(p)
    return out


def _pebbles(batch, rng, count, colour, r=(0.015, 0.035), inside=0.9, avoid=(), clear=0.0, spread=0.12):
    """Small angular stones lying about."""
    for x, y in _scatter(rng, count, inside, avoid, clear):
        rr = rng.uniform(*r)
        batch.blob((x, y, rr * 0.3), rr, _vary(rng, colour, spread), scale=(1.0, rng.uniform(0.7, 1.0), 0.6), subdiv=1, jitter=0.3, rng=rng, turn=rng.uniform(0, math.tau))


# -----------------------------------------------------------------------------
# Horses
# -----------------------------------------------------------------------------


def horses():
    """A small paddock: a post-and-rail fence round trodden grass, three
    horses grazing or standing (bay, chestnut and grey), a trough and hay.
    The horses are the stables' (`army.Horse` at the buildings' scale)."""
    m = _mats()
    _pad(m["trodden"], 0.95, fade=0.3, opacity=0.8)
    c = 0.86
    corners = [(-c, -c), (c, -c), (c, c), (-c, c)]
    for a, b in zip(corners, corners[1:] + corners[:1]):
        _fence(m, a, b, posts=5, h=0.24, mat="timber", rail="wood")
    _paddock_horse(-0.38, 0.34, rot=math.radians(-45), coat="chestnut", t=0.55)
    _paddock_horse(0.42, 0.22, rot=math.radians(135), coat="bay", t=0.2, graze=True)
    _paddock_horse(-0.05, -0.4, rot=math.radians(200), coat="grey", t=0.8, graze=True)
    _trough(m, 0.05, 0.66, length=0.36)
    _hay_pile(m, 0.62, -0.5, r=0.13, seed=3)


# -----------------------------------------------------------------------------
# Salt
# -----------------------------------------------------------------------------


def _rake(m, foot, top):
    """A wooden salt rake leaning from `foot` (its head on the ground) to
    `top`: a long handle and a toothed board across it."""
    stretch(rod(0.011, m["wood"], verts=6), foot, top)
    d = Vector(top) - Vector(foot)
    across = math.atan2(d.y, d.x) + math.pi / 2
    head = Vector(foot) + Vector((0.0, 0.0, 0.02))
    box((0.2, 0.024, 0.03), tuple(head), m["wood"], rot=(0, 0, across))
    for k in range(5):
        s = -0.08 + 0.04 * k
        box((0.012, 0.012, 0.03), (head.x + s * math.cos(across), head.y + s * math.sin(across), 0.008), m["timber"], rot=(0, 0, across), bevel=False)


def salt():
    """White salt pans: six shallow square pans behind low clay banks, some
    still brine, some crusted white and raked into little heaps, three
    conical mounds of salt crystals at the back and a wooden rake leaning
    on one."""
    m = _mats()
    rng = random.Random(2)
    _pad(m["salt_flat"], 0.97, fade=0.22, opacity=0.78)
    pan, wall, h = 0.58, 0.055, 0.05
    cells = [(-0.6, -0.6, "brine"), (0.0, -0.6, "crust"), (0.6, -0.6, "brine"), (-0.6, 0.0, "half"), (0.0, 0.0, "brine"), (-0.6, 0.6, "crust")]
    crystals = Batch("salt_crystals")
    for x, y, state in cells:
        for s in (-1, 1):
            box((pan + wall, wall, h), (x, y + s * pan / 2, h / 2), m["bund"])
            box((wall, pan + wall, h), (x + s * pan / 2, y, h / 2), m["bund"])
        inner = pan - wall
        box((inner, inner, 0.014), (x, y, 0.007), m["pan_floor"], bevel=False)
        if state in ("brine", "half"):
            box((inner, inner, 0.004), (x, y, 0.03), m["brine"], bevel=False)
        if state == "crust":
            box((inner - 0.01, inner - 0.01, 0.022), (x, y, 0.022), m["salt"])
            for k in range(3):
                hx, hy = x + rng.uniform(-0.15, 0.15), y + rng.uniform(-0.15, 0.15)
                heap = sphere(0.07, (hx, hy, 0.03), m["salt"], scale=(1.0, 1.0, 0.55), subdiv=2)
                lumpy(heap, strength=0.015, size=0.04, seed=20 + k)
        if state == "half":
            # Crystals forming on the brine in rafts.
            for _ in range(14):
                px, py = x + rng.uniform(-0.22, 0.22), y + rng.uniform(-0.22, 0.22)
                crystals.blob((px, py, 0.03), rng.uniform(0.02, 0.045), _vary(rng, (0.95, 0.95, 0.93), 0.04), scale=(1.0, 1.0, 0.25), subdiv=1, jitter=0.25, rng=rng)
    # Mounds of harvested salt in the back corner.
    for i, (x, y, r, top) in enumerate(((0.62, 0.6, 0.21, 0.32), (0.18, 0.66, 0.16, 0.24), (0.66, 0.14, 0.17, 0.26))):
        cone = cylinder(r, top, (x, y, top / 2), m["salt"], verts=20, radius_top=0.015)
        lumpy(cone, strength=0.02, size=0.06, seed=30 + i)
        for _ in range(10):
            a = rng.uniform(0, math.tau)
            d = r * rng.uniform(0.95, 1.25)
            crystals.blob((x + d * math.cos(a), y + d * math.sin(a), 0.01), rng.uniform(0.012, 0.025), _vary(rng, (0.96, 0.96, 0.94), 0.04), subdiv=1, jitter=0.3, rng=rng)
    crystals.done(_tinted("rare_salt_crystals", roughness=0.35, grain=120.0, spread=(0.92, 1.04)), smooth=False)
    _rake(m, (0.28, 0.3, 0.0), (0.52, 0.5, 0.25))


# -----------------------------------------------------------------------------
# Spices
# -----------------------------------------------------------------------------

POD_RED = (0.78, 0.07, 0.03)
POD_ORANGE = (0.95, 0.38, 0.03)


def _spice_basket(m, x, y, r, fill, seed):
    """A round woven basket heaped with ground spice."""
    cylinder(r * 0.88, r * 0.95, (x, y, r * 0.475), m["wicker"], verts=18, radius_top=r)
    ring(r, 0.012, (x, y, r * 0.95), m["wicker"], segments=20)
    for k in range(3):
        ring(r * (0.9 + 0.035 * k), 0.006, (x, y, r * (0.25 + 0.25 * k)), tint(m["wicker"], 0.75), segments=20)
    heap = cylinder(r * 0.96, r * 0.55, (x, y, r * 0.95 + r * 0.27), m[fill], verts=18, radius_top=r * 0.18)
    lumpy(heap, strength=0.01, size=0.03, seed=seed)


def spices():
    """Rows of low chilli bushes bright with red and orange pods on red
    earth, and two woven baskets heaped with ground spice."""
    m = _mats()
    rng = random.Random(3)
    _pad(m["red_soil"], 0.95, fade=0.3, opacity=0.78)
    cards = flora.Cards("spice_leaves", flora.leaves("rare_spice_leaf", (0.14, 0.32, 0.06), (0.04, 0.12, 0.02)))
    pods = Batch("spice_pods")
    stems = Batch("spice_stems")
    rows = ((0.62, -0.78, 0.78), (0.2, -0.78, 0.78), (-0.22, -0.3, 0.78), (-0.64, 0.12, 0.78))
    for y0, x0, x1 in rows:
        n = int((x1 - x0) / 0.26) + 1
        for k in range(n):
            x = x0 + (x1 - x0) * k / max(n - 1, 1) + rng.uniform(-0.03, 0.03)
            y = y0 + rng.uniform(-0.03, 0.03)
            h = rng.uniform(0.2, 0.27)
            r = rng.uniform(0.11, 0.14)
            stems.tube([Vector((x, y, 0.0)), Vector((x, y, h * 0.4))], [0.012, 0.009], _vary(rng, (0.2, 0.15, 0.08)), sides=5)
            flora.crown(cards, rng, (x, y, h * 0.58), (r, r, h * 0.42), 210, 0.045)
            # Pods all over the outside of the bush, hanging.
            for _ in range(30):
                a = rng.uniform(0, math.tau)
                up = rng.uniform(-0.25, 0.95)
                d = Vector((math.cos(a) * math.sqrt(1 - up * up), math.sin(a) * math.sqrt(1 - up * up), up))
                at = Vector((x, y, h * 0.58)) + Vector((d.x * r * 1.02, d.y * r * 1.02, d.z * h * 0.44))
                hang = Vector((d.x * 0.35 + rng.uniform(-0.2, 0.2), d.y * 0.35 + rng.uniform(-0.2, 0.2), -1.0))
                colour = POD_RED if rng.random() < 0.6 else POD_ORANGE
                pods.spindle(at, hang, rng.uniform(0.045, 0.065), rng.uniform(0.011, 0.014), _vary(rng, colour, 0.1), sides=6, rings=4)
    cards.finish()
    stems.done(fields.crop_material())
    pods.done(_tinted("rare_spice_pods", roughness=0.32, grain=40.0, spread=(0.9, 1.08)))
    _spice_basket(m, -0.62, -0.6, 0.13, "chili_powder", 41)
    _spice_basket(m, -0.24, -0.78, 0.12, "turmeric", 42)


# -----------------------------------------------------------------------------
# Copper
# -----------------------------------------------------------------------------


def copper():
    """A brown rocky outcrop streaked green-blue with verdigris, and lumps
    of copper ore, raw metal glinting through their green, lying in front."""
    m = _mats()
    rng = random.Random(4)
    _pad(m["gravel"], 0.95, fade=0.4, opacity=0.78, round_=True)
    rock = _crusted("rare_copper_rock", (0.3, 0.22, 0.15), (0.13, 0.09, 0.06), (0.06, 0.5, 0.4), cover=0.45, scale=3.2, streak=0.22)
    green = _crusted("rare_copper_green", (0.27, 0.2, 0.14), (0.12, 0.08, 0.05), (0.05, 0.46, 0.38), cover=0.7, scale=4.5, streak=0.3)
    crevice = paint("rare_copper_crevice", (0.17, 0.14, 0.11), (0.1, 0.08, 0.06), scale=5)
    _outcrop(
        [(0.32, 0.36, 0.52, 0.56, 0.8), (-0.26, 0.5, 0.34, 0.38, 0.8), (0.56, -0.2, 0.34, 0.34, 0.8), (0.02, 0.06, 0.28, 0.22, 0.7)],
        (rock, green, crevice, rock),
        seed=40,
    )
    ore = Batch("copper_ore")
    for x, y in [(-0.42, -0.38), (-0.2, -0.56), (-0.58, -0.12), (0.0, -0.38), (-0.66, -0.6), (0.24, -0.6), (-0.4, 0.1), (0.55, -0.66)]:
        r = rng.uniform(0.045, 0.08)
        colour = (0.78, 0.4, 0.18) if rng.random() < 0.6 else (0.24, 0.58, 0.48)
        ore.blob((x, y, r * 0.45), r, _vary(rng, colour), scale=(1.1, 0.9, 0.75), subdiv=2, jitter=0.22, rng=rng, turn=rng.uniform(0, math.tau))
    ore.done(_tinted("rare_copper_ore", roughness=0.35, metallic=0.55, grain=50.0), smooth=False)
    loose = Batch("copper_stones")
    _pebbles(loose, rng, 26, (0.26, 0.2, 0.15), avoid=[(0.32, 0.36)], clear=0.5)
    loose.done(_tinted("rare_copper_stones", roughness=0.85), smooth=False)


# -----------------------------------------------------------------------------
# Marble
# -----------------------------------------------------------------------------


def marble():
    """A white, grey-veined marble outcrop, cut back in steps where blocks
    have been taken, and a few squared blocks lying and stacked in front."""
    m = _mats()
    rng = random.Random(5)
    _pad(m["pale_dust"], 0.92, fade=0.45, opacity=0.66, round_=True)
    white = _marble("rare_marble")
    grey = _marble("rare_marble_grey", base=(0.74, 0.74, 0.73), vein=(0.32, 0.33, 0.36))
    crevice = paint("rare_marble_crevice", (0.6, 0.6, 0.6), (0.5, 0.5, 0.51), scale=5)
    _outcrop(
        [(0.34, 0.36, 0.55, 0.5, 0.65), (-0.24, 0.52, 0.36, 0.36, 0.65), (0.58, -0.18, 0.36, 0.32, 0.65)],
        (white, grey, crevice, white),
        seed=50,
        sides=7,
    )
    # Quarried steps: square cuts into the outcrop's front.
    box((0.5, 0.4, 0.2), (0.12, 0.16, 0.1), white, rot=(0, 0, math.radians(8)))
    box((0.36, 0.3, 0.32), (0.32, 0.28, 0.16), white, rot=(0, 0, math.radians(8)))
    # Cut blocks.
    for (x, y, z, sx, sy, sz, turn) in (
        (-0.42, -0.36, 0.0, 0.34, 0.24, 0.2, 0.3),
        (-0.4, -0.34, 0.2, 0.28, 0.2, 0.17, 0.45),
        (0.12, -0.6, 0.0, 0.3, 0.24, 0.2, -0.25),
        (-0.72, 0.08, 0.0, 0.22, 0.22, 0.16, 0.8),
        (-0.66, -0.74, 0.0, 0.2, 0.16, 0.12, -0.5),
    ):
        box((sx, sy, sz), (x, y, z + sz / 2), white if rng.random() < 0.7 else grey, rot=(0, 0, turn))
    chips = Batch("marble_chips")
    _pebbles(chips, rng, 34, (0.9, 0.9, 0.88), r=(0.012, 0.03), avoid=[(0.34, 0.36)], clear=0.45, spread=0.06)
    chips.done(_tinted("rare_marble_chips", roughness=0.45, spread=(0.92, 1.04)), smooth=False)


# -----------------------------------------------------------------------------
# Papyrus
# -----------------------------------------------------------------------------

PAPYRUS_STEM = (0.2, 0.4, 0.07)
PAPYRUS_HEAD = (0.46, 0.6, 0.1)


def papyrus():
    """A small marshy pool thick with papyrus: tall three-sided stems, each
    crowned with a burst of fine rays like an open umbrella, thickest at
    the back, round dark still water in front."""
    m = _mats()
    rng = random.Random(6)
    _pad(m["mud"], 0.95, fade=0.35, opacity=0.8, round_=True)
    pool = cylinder(1.0, 0.008, (-0.2, -0.22, 0.014), fields.paddy_water(), verts=48, smooth=False)
    pool.scale = (0.56, 0.5, 1.0)
    reeds = Batch("papyrus")
    sedge = Batch("sedge")
    centre = Vector((-0.2, -0.22, 0.0))
    stems = 0
    while stems < 95:
        x, y = rng.uniform(-0.9, 0.9), rng.uniform(-0.9, 0.9)
        if math.hypot(x, y) > 0.95:
            continue
        # Open water in front: only a few stems stand in it.
        off = math.hypot((x - centre.x) / 0.56, (y - centre.y) / 0.5)
        if off < 0.75 or (off < 1.0 and rng.random() < 0.7):
            continue
        back = (x + y + 1.8) / 3.6  # 0 at the front corner, 1 at the back
        h = rng.uniform(0.55, 0.75) + 0.55 * back * rng.uniform(0.7, 1.0)
        base = Vector((x, y, 0.0))
        lean = Vector((rng.uniform(-0.08, 0.08), rng.uniform(-0.08, 0.08), 0.0))
        stalk = fields._curve(base, lean, h, points=4)
        reeds.tube(stalk, [0.011, 0.009, 0.007, 0.005], _vary(rng, PAPYRUS_STEM, 0.12), sides=3)
        top = stalk[-1]
        rays = 34
        for k in range(rays):
            heading = math.tau * k / rays + rng.uniform(-0.1, 0.1)
            reeds.blade(top, heading, rng.uniform(0.12, 0.18), 0.008, rise=rng.uniform(0.5, 1.1), droop=rng.uniform(1.0, 1.6), tint=_vary(rng, PAPYRUS_HEAD, 0.14), segments=4, twist=1.2)
        # Sheaths and sedge at the foot.
        for _ in range(3):
            sedge.blade(base, rng.uniform(0, math.tau), rng.uniform(0.08, 0.14), 0.009, rise=rng.uniform(1.0, 1.6), droop=rng.uniform(0.8, 1.4), tint=_vary(rng, (0.16, 0.3, 0.06), 0.15))
        stems += 1
    # Rushes along the water's edge.
    for _ in range(60):
        a = rng.uniform(0, math.tau)
        p = centre + Vector((math.cos(a) * 0.56 * rng.uniform(0.92, 1.1), math.sin(a) * 0.5 * rng.uniform(0.92, 1.1), 0.0))
        if abs(p.x) > 0.92 or abs(p.y) > 0.92:
            continue
        for _ in range(3):
            sedge.blade(p, rng.uniform(0, math.tau), rng.uniform(0.07, 0.12), 0.008, rise=rng.uniform(1.2, 1.8), droop=rng.uniform(0.6, 1.2), tint=_vary(rng, (0.2, 0.34, 0.08), 0.15))
    reeds.done(fields.crop_material())
    sedge.done(fields.crop_material())


# -----------------------------------------------------------------------------
# Furs
# -----------------------------------------------------------------------------

FUR_BROWN = (0.2, 0.1, 0.05)
FUR_GREY = (0.36, 0.34, 0.32)
FUR_FOX = (0.62, 0.22, 0.04)
FUR_WHITE = (0.88, 0.86, 0.8)
FUR_DARK = (0.07, 0.05, 0.04)
HIDE_SIDE = (0.66, 0.48, 0.28)  # the flesh side of a stretched hide


def _hide_outline(w, h, rng, n=40):
    """A pelt's outline, centred, `w` across and `h` long (in its own x,
    y): an oval with four leg stubs, a neck and a tail."""
    bumps = [(math.radians(a), s, k) for a, s, k in ((45, 0.3, 0.2), (135, 0.3, 0.2), (225, 0.3, 0.22), (315, 0.3, 0.22), (90, 0.18, 0.16), (270, 0.25, 0.16))]
    pts = []
    for i in range(n):
        t = math.tau * i / n
        r = 1.0 + rng.uniform(-0.03, 0.03)
        for a, s, k in bumps:
            d = (t - a + math.pi) % math.tau - math.pi
            r += s * math.exp(-((d / k) ** 2))
        pts.append((math.cos(t) * r * w / 2 / 1.25, math.sin(t) * r * h / 2 / 1.2))
    return pts


def _fur():
    """Fur: each pelt's own colour, streaked along its length (Y) and
    raised into a fine pile."""
    return _tinted("rare_fur", roughness=1.0, grain=26.0, spread=(0.55, 1.15), stretch=(1.0, 0.16, 1.0), bump=0.7)


def _stretched_hide(m, x, y, turn, w, h, height, colour, flesh, rng, name):
    """A pole frame (two posts, two bars, lashed) with a hide laced in it,
    standing in the plane `turn` faces across."""
    root = empty(f"frame_{name}")
    root.location = (x, y, 0.0)
    root.rotation_euler = (0, 0, turn)
    post = m["pole"]
    fw = w / 2 + 0.07
    for s in (-1, 1):
        cylinder(0.018, height + 0.04, (s * fw, 0.0, (height + 0.04) / 2), post, verts=8, parent=root)
    for z in (0.08, height - 0.02):
        cylinder(0.015, 2 * fw + 0.08, (0.0, 0.0, z), post, verts=8, rot=(0, math.pi / 2, 0), parent=root)
    for s in (-1, 1):
        for z in (0.08, height - 0.02):
            ring(0.022, 0.006, (s * fw, 0.0, z), m["rope"], parent=root, segments=10)
    # The hide in the frame's plane (local X across, Z up).
    mid = (0.08 + height - 0.02) / 2
    outline = _hide_outline(w, h, rng)
    hide = Batch(f"hide_{name}")
    hide.pelt(outline, -0.006, 0.012, 0.018, flesh if flesh else colour, seed=len(name) * 7)
    obj = hide.done(_fur())
    obj.parent = root
    obj.location = (0.0, 0.0, mid)
    obj.rotation_euler = (math.pi / 2, 0, 0)
    # Laces from the hide's edge to the frame.
    for k in range(0, len(outline), 4):
        px, pz = outline[k]
        if abs(px) / (w / 2) > abs(pz) / (h / 2):
            end = (math.copysign(fw, px), 0.0, mid + pz)
        else:
            end = (px, 0.0, 0.08 if pz < 0 else height - 0.02)
        if end[2] < 0.08 or end[2] > height - 0.02:
            continue
        lace = rod(0.004, m["rope"], parent=root, verts=4)
        stretch(lace, (px * 0.94, 0.0, mid + pz * 0.94), end)
    return root


def furs():
    """A clearing with pelts stretched on pole frames, one laced in a hoop,
    and a heap of furs of every colour: brown, grey, fox red, white."""
    m = _mats()
    rng = random.Random(7)
    _pad(m["litter"], 0.95, fade=0.4, opacity=0.75, round_=True)
    # Frames face the camera's way (across the -X/-Y diagonal).
    face = math.radians(-45)
    _stretched_hide(m, 0.3, 0.44, face, 0.44, 0.52, 0.66, FUR_BROWN, HIDE_SIDE, rng, "a")
    _stretched_hide(m, -0.36, 0.52, face + 0.25, 0.38, 0.46, 0.58, FUR_GREY, None, rng, "b")
    _stretched_hide(m, 0.6, -0.26, face - 0.3, 0.34, 0.42, 0.54, FUR_FOX, None, rng, "c")
    # A beaver pelt in a willow hoop, leaning on a stump.
    hoop = empty("hoop")
    hoop.location = (-0.05, 0.05, 0.2)
    hoop.rotation_euler = (math.radians(70), 0, math.radians(-45))
    ring(0.17, 0.011, (0, 0, 0), m["pole"], parent=hoop, segments=28)
    beaver = Batch("beaver")
    beaver.pelt([(math.cos(a) * 0.15, math.sin(a) * 0.14) for a in (math.tau * k / 36 for k in range(36))], -0.006, 0.01, 0.02, (0.3, 0.15, 0.06), seed=5)
    beaver.done(_fur()).parent = hoop
    cylinder(0.07, 0.12, (0.06, 0.2, 0.06), m["bark"], verts=10)
    # A heap of furs, the top ones folded over.
    heap = Batch("fur_heap")
    colours = (FUR_DARK, FUR_FOX, FUR_GREY, FUR_WHITE, FUR_BROWN, FUR_FOX)
    for k, colour in enumerate(colours):
        cx, cy = -0.45 + rng.uniform(-0.06, 0.06), -0.42 + rng.uniform(-0.06, 0.06)
        turn = rng.uniform(0, math.tau)
        w, h = rng.uniform(0.3, 0.38), rng.uniform(0.38, 0.48)
        z = 0.032 * k
        pts = [(cx + px * math.cos(turn) - py * math.sin(turn), cy + px * math.sin(turn) + py * math.cos(turn)) for px, py in _hide_outline(w, h, rng, n=32)]
        heap.pelt(pts, z, 0.014, 0.03, _vary(rng, colour, 0.06), seed=k)
    # Two furs thrown down by the heap.
    for x, y, colour in ((-0.12, -0.74, FUR_WHITE), (-0.76, -0.08, FUR_GREY)):
        heap.pelt([(x + px, y + py) for px, py in _hide_outline(0.26, 0.34, rng, n=32)], 0.0, 0.01, 0.022, colour, seed=int(x * 50))
    pile = heap.done(_fur())
    lumpy(pile, strength=0.012, size=0.05, seed=71)


# -----------------------------------------------------------------------------
# Cotton
# -----------------------------------------------------------------------------

COTTON_STEM = (0.36, 0.2, 0.12)
COTTON_WHITE = (0.96, 0.96, 0.94)


def cotton():
    """A patch of cotton in rows on tilled earth: low bushy plants of
    reddish stems and a few leaves, bursting with fluffy white bolls."""
    m = _mats()
    rng = random.Random(8)
    _pad(m["tilled"], 0.95, fade=0.25, opacity=0.78)
    cards = flora.Cards("cotton_leaves", flora.leaves("rare_cotton_leaf", (0.2, 0.32, 0.08), (0.08, 0.14, 0.03)))
    stems = Batch("cotton_stems")
    bolls = Batch("cotton_bolls")
    bracts = Batch("cotton_bracts")
    step = 0.27
    for j in range(7):
        y = -0.81 + step * j
        for i in range(7):
            x = -0.81 + step * i + (step / 2 if j % 2 else 0.0) + rng.uniform(-0.03, 0.03)
            if abs(x) > 0.86:
                continue
            base = Vector((x, y + rng.uniform(-0.03, 0.03), 0.0))
            h = rng.uniform(0.26, 0.36)
            tips = []
            for _ in range(rng.randint(3, 4)):
                a = rng.uniform(0, math.tau)
                spread = rng.uniform(0.05, 0.11)
                tip = base + Vector((math.cos(a) * spread, math.sin(a) * spread, h * rng.uniform(0.75, 1.0)))
                mid = base.lerp(tip, 0.5) + Vector((0.0, 0.0, 0.03))
                stems.tube([base, mid, tip], [0.008, 0.006, 0.004], _vary(rng, COTTON_STEM), sides=4)
                tips.append((mid, tip))
            flora.crown(cards, rng, tuple(base + Vector((0.0, 0.0, h * 0.55))), (0.1, 0.1, h * 0.35), 45, 0.05)
            for mid, tip in tips:
                for at in (tip, mid.lerp(tip, rng.uniform(0.3, 0.6))):
                    c = at + Vector((rng.uniform(-0.015, 0.015), rng.uniform(-0.015, 0.015), 0.02))
                    bracts.blob(c - Vector((0.0, 0.0, 0.012)), 0.022, _vary(rng, (0.3, 0.2, 0.1)), scale=(1.0, 1.0, 0.5), subdiv=1, jitter=0.3, rng=rng, ground=False)
                    for _ in range(4):
                        o = Vector((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-0.2, 1))).normalized() * 0.018
                        bolls.blob(c + o, rng.uniform(0.022, 0.028), _vary(rng, COTTON_WHITE, 0.04), subdiv=1, ground=False)
    cards.finish()
    stems.done(fields.crop_material())
    bracts.done(fields.crop_material(), smooth=False)
    bolls.done(_tinted("rare_cotton_bolls", roughness=0.95, grain=160.0, spread=(0.88, 1.03)))


# -----------------------------------------------------------------------------
# Gems
# -----------------------------------------------------------------------------

VIOLET = (0.5, 0.1, 0.92)
BLUE = (0.1, 0.32, 1.0)


def _crystal_cluster(batch, rng, at, colour, count, size, out=(0.0, 0.0)):
    """Crystals bursting from one point, leaning outward."""
    for _ in range(count):
        axis = Vector((rng.uniform(-0.55, 0.55) + out[0], rng.uniform(-0.55, 0.55) + out[1], 1.0))
        length = size * rng.uniform(0.7, 1.3)
        batch.prism(Vector(at) + Vector((rng.uniform(-0.03, 0.03), rng.uniform(-0.03, 0.03), 0.0)), axis, length, length * rng.uniform(0.16, 0.22), _vary(rng, colour, 0.15), spin=rng.uniform(0, 1))


def gems():
    """A dark rocky outcrop broken open on clusters of bright violet and
    blue crystals, more of them sparkling on the ground in front."""
    m = _mats()
    rng = random.Random(9)
    _pad(m["dark_gravel"], 0.95, fade=0.4, opacity=0.75, round_=True)
    rock = paint("rare_gem_rock", (0.11, 0.11, 0.13), (0.04, 0.04, 0.05), scale=5)
    rock2 = paint("rare_gem_rock_2", (0.16, 0.15, 0.19), (0.07, 0.065, 0.08), scale=5)
    crevice = paint("rare_gem_crevice", (0.07, 0.07, 0.08), (0.04, 0.04, 0.05), scale=5)
    _outcrop(
        [(0.32, 0.34, 0.5, 0.5, 0.8), (-0.3, 0.48, 0.34, 0.36, 0.8), (0.54, -0.26, 0.32, 0.3, 0.8), (-0.14, -0.08, 0.22, 0.15, 0.7)],
        (rock, rock2, crevice, rock),
        seed=60,
    )
    gems_ = Batch("crystals")
    for at, colour, count, size, out in (
        ((0.06, 0.12, 0.16), VIOLET, 8, 0.3, (-0.5, -0.5)),
        ((0.3, -0.06, 0.18), BLUE, 7, 0.26, (-0.3, -0.6)),
        ((-0.36, 0.22, 0.12), VIOLET, 6, 0.24, (-0.6, -0.2)),
        ((-0.46, -0.42, 0.0), BLUE, 6, 0.2, (0.0, 0.0)),
        ((0.12, -0.56, 0.0), VIOLET, 5, 0.18, (0.0, 0.0)),
        ((0.5, 0.36, 0.38), BLUE, 6, 0.22, (-0.3, -0.3)),
        ((-0.12, 0.55, 0.26), VIOLET, 5, 0.2, (-0.3, -0.4)),
        ((-0.7, 0.0, 0.0), VIOLET, 4, 0.14, (0.0, 0.0)),
        ((0.62, -0.62, 0.0), BLUE, 4, 0.14, (0.0, 0.0)),
    ):
        _crystal_cluster(gems_, rng, at, colour, count, size, out)
    gems_.done(_tinted("rare_crystal", roughness=0.12, grain=20.0, spread=(0.85, 1.15), glow=0.35, coat=0.6), smooth=False)
    loose = Batch("gem_stones")
    _pebbles(loose, rng, 24, (0.12, 0.12, 0.14), avoid=[(0.32, 0.34)], clear=0.5)
    loose.done(_tinted("rare_gem_stones", roughness=0.8), smooth=False)


# -----------------------------------------------------------------------------
# Wine
# -----------------------------------------------------------------------------

GRAPE = (0.3, 0.06, 0.34)
VINE_LEAF = ((0.2, 0.36, 0.07), (0.07, 0.15, 0.03))


def wine():
    """A few short rows of grapevines trained on stakes and wires, heavy
    with purple bunches, and wine barrels at the end of the rows."""
    m = _mats()
    rng = random.Random(10)
    _pad(m["dry_soil"], 0.95, fade=0.25, opacity=0.78)
    cards = flora.Cards("vine_leaves", flora.leaves("rare_vine_leaf", *VINE_LEAF))
    wood = Batch("vine_wood")
    grapes = Batch("grapes")
    height = 0.34
    for y, x0, x1 in ((0.56, -0.82, 0.82), (0.06, -0.82, 0.82), (-0.44, -0.3, 0.82)):
        # Stakes and two wires.
        n = int((x1 - x0) / 0.4) + 1
        for k in range(n):
            x = x0 + (x1 - x0) * k / (n - 1)
            box((0.03, 0.03, height + 0.08), (x, y, (height + 0.08) / 2), m["timber"])
        for z in (0.2, height):
            wood.tube([Vector((x0, y, z)), Vector((x1, y, z))], [0.004, 0.004], (0.42, 0.42, 0.42), sides=4)
        # Gnarled trunks to the wire, cordons along it.
        x = x0 + 0.1
        while x < x1 - 0.05:
            base = Vector((x, y, 0.0))
            trunk = [base, base + Vector((0.01, 0.006, 0.12)), base + Vector((-0.006, 0.0, 0.24)), base + Vector((0.0, 0.0, height))]
            wood.tube(trunk, [0.016, 0.013, 0.011, 0.009], _vary(rng, (0.22, 0.14, 0.08)), sides=5)
            for d in (-1, 1):
                wood.tube([trunk[-1], trunk[-1] + Vector((d * 0.06, 0.0, 0.012)), trunk[-1] + Vector((d * 0.11, 0.0, 0.0))], [0.008, 0.007, 0.005], _vary(rng, (0.22, 0.14, 0.08)), sides=4)
            x += 0.22
        # A hedge of leaves over the wire.
        for _ in range(int(380 * (x1 - x0))):
            lx = rng.uniform(x0, x1)
            centre = Vector((lx, y + rng.uniform(-0.08, 0.08), height + rng.uniform(-0.13, 0.07)))
            normal = Vector((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(0.2, 1.0))).normalized()
            across = normal.cross(Vector((0.0, 0.0, 1.0)))
            if across.length < 1e-3:
                across = Vector((1.0, 0.0, 0.0))
            across = across.normalized() * 0.065
            along = normal.cross(across).normalized() * 0.065
            cards.card(centre, across, along, flora._tint(rng, rng.uniform(0.0, 0.6)))
        # Bunches hanging below the leaves, on both sides.
        for _ in range(int(16 * (x1 - x0))):
            bx = rng.uniform(x0 + 0.05, x1 - 0.05)
            side = rng.choice((-1, 1))
            top = Vector((bx, y + side * rng.uniform(0.07, 0.1), height - 0.1))
            for k in range(22):
                layer = k // 5
                a = rng.uniform(0, math.tau)
                r = 0.026 * (1.0 - layer * 0.2)
                grapes.blob(top + Vector((math.cos(a) * r, math.sin(a) * r, -layer * 0.022)), 0.015, _vary(rng, GRAPE, 0.18), subdiv=1, ground=False)
    cards.finish()
    wood.done(fields.crop_material())
    grapes.done(_tinted("rare_grapes", roughness=0.3, grain=60.0, spread=(0.85, 1.1)))
    _barrel(m, -0.7, -0.66, r=0.1, h=0.26, rot=0.3)
    _barrel(m, -0.62, -0.92 + 0.1, r=0.09, h=0.24, rot=math.radians(-45), lying=True)
    # A basket of picked grapes.
    cylinder(0.08, 0.08, (-0.78, -0.3, 0.04), m["wicker"], verts=14, radius_top=0.095)
    pick = Batch("picked")
    for _ in range(26):
        a, d = rng.uniform(0, math.tau), rng.uniform(0.0, 0.07)
        pick.blob((-0.78 + d * math.cos(a), -0.3 + d * math.sin(a), 0.085 + rng.uniform(0.0, 0.03)), 0.016, _vary(rng, GRAPE, 0.18), subdiv=1, ground=False)
    pick.done(_tinted("rare_grapes", roughness=0.3, grain=60.0, spread=(0.85, 1.1)))


# -----------------------------------------------------------------------------
# Silk
# -----------------------------------------------------------------------------

COCOON = (0.97, 0.96, 0.9)
COCOON_GOLD = (0.92, 0.82, 0.5)


def _cocoon(batch, rng, at, lying=False):
    turn = rng.uniform(0, math.tau)
    colour = COCOON if rng.random() < 0.85 else COCOON_GOLD
    scale = (1.7, 1.0, 1.0) if lying else (1.0, 1.0, 1.6)
    tilt = (0.0, 0.0) if lying else (rng.uniform(-0.3, 0.3), rng.uniform(-0.3, 0.3))
    batch.blob(at, 0.021, _vary(rng, colour, 0.04), scale=scale, subdiv=2, turn=turn, tilt=tilt, ground=False)


def silk():
    """Mulberry bushes hung with white silk cocoons, and flat round woven
    trays of cocoons laid out in front of them."""
    m = _mats()
    rng = random.Random(11)
    _pad(m["meadow"], 0.95, fade=0.35, opacity=0.78, round_=True)
    cards = flora.Cards("mulberry_leaves", flora.leaves("rare_mulberry_leaf", (0.2, 0.4, 0.08), (0.07, 0.17, 0.03)))
    bark = flora.bark("rare_mulberry_bark", (0.36, 0.28, 0.2), (0.16, 0.12, 0.08), scale=12.0)
    cocoons = Batch("cocoons")
    for x, y, r, h in ((0.46, 0.44, 0.3, 0.66), (-0.26, 0.56, 0.26, 0.58), (0.6, -0.16, 0.25, 0.54)):
        flora.limb((x, y, 0.0), (0.02, -0.01, 1.0), h * 0.5, 0.035, 0.022, bark)
        for k in range(3):
            a = rng.uniform(0, math.tau)
            flora.limb((x, y, h * 0.35), (math.cos(a) * 0.6, math.sin(a) * 0.6, 1.0), h * 0.35, 0.018, 0.008, bark)
        centre = Vector((x, y, h - r * 0.75))
        clusters = [(centre + Vector((0.0, 0.0, r * 0.2)), r * 0.55)]
        turn = rng.uniform(0, math.tau)
        for k in range(4):
            a = turn + math.tau * k / 4 + rng.uniform(-0.3, 0.3)
            clusters.append((centre + Vector((math.cos(a) * r * 0.5, math.sin(a) * r * 0.5, rng.uniform(-0.25, 0.1) * r)), r * rng.uniform(0.45, 0.55)))
        for c, cr in clusters:
            flora.crown(cards, rng, tuple(c), (cr, cr, cr * 0.8), 190, 0.075)
        # Cocoons on the outside of the clusters, more on the side in view.
        for _ in range(26):
            c, cr = rng.choice(clusters)
            a = rng.uniform(math.radians(120), math.radians(330))
            up = rng.uniform(-0.4, 0.8)
            d = Vector((math.cos(a) * math.sqrt(1 - up * up), math.sin(a) * math.sqrt(1 - up * up), up))
            _cocoon(cocoons, rng, c + Vector((d.x * cr, d.y * cr, d.z * cr * 0.8)))
    cards.finish()
    # Trays of cocoons on low trestles.
    for x, y, r in ((-0.42, -0.3, 0.23), (0.08, -0.62, 0.21), (-0.68, 0.2, 0.19)):
        for s in (-1, 1):
            box((0.04, r * 1.6, 0.06), (x + s * r * 0.5, y, 0.03), m["timber"])
        cylinder(r, 0.02, (x, y, 0.07), m["wicker"], verts=28)
        ring(r, 0.014, (x, y, 0.085), tint(m["wicker"], 0.85), segments=28)
        for k in range(int(900 * r * r)):
            a, d = rng.uniform(0, math.tau), r * 0.86 * math.sqrt(rng.random())
            _cocoon(cocoons, rng, (x + d * math.cos(a), y + d * math.sin(a), 0.098), lying=True)
    cocoons.done(_tinted("rare_cocoons", roughness=0.75, grain=140.0, spread=(0.9, 1.04)))


# -----------------------------------------------------------------------------
# Iron
# -----------------------------------------------------------------------------


def iron():
    """Rust-red rock, banded darker and lighter, with chunks of dark,
    metallic iron ore heaped and scattered in front."""
    m = _mats()
    rng = random.Random(12)
    _pad(m["rust_earth"], 0.95, fade=0.4, opacity=0.75, round_=True)
    rock = _crusted("rare_iron_rock", (0.36, 0.09, 0.04), (0.17, 0.04, 0.02), (0.5, 0.18, 0.05), cover=0.45, scale=3.0, streak=0.3)
    dark = _crusted("rare_iron_dark", (0.26, 0.07, 0.035), (0.12, 0.03, 0.02), (0.07, 0.06, 0.06), cover=0.35, scale=4.0)
    crevice = paint("rare_iron_crevice", (0.15, 0.07, 0.05), (0.09, 0.04, 0.03), scale=5)
    _outcrop(
        [(0.32, 0.36, 0.52, 0.54, 0.85), (-0.28, 0.5, 0.34, 0.38, 0.8), (0.56, -0.24, 0.32, 0.32, 0.8)],
        (rock, dark, crevice, rock),
        seed=70,
    )
    ore = Batch("iron_ore")
    # A heap in front, and chunks about.
    for k in range(18):
        a, d = rng.uniform(0, math.tau), 0.15 * math.sqrt(rng.random())
        r = rng.uniform(0.04, 0.065)
        z = max(0.0, 0.12 - d * 0.7) * rng.uniform(0.6, 1.0)
        ore.blob((-0.38 + d * math.cos(a), -0.36 + d * math.sin(a), z + r * 0.4), r, _vary(rng, (0.1, 0.095, 0.1), 0.12), subdiv=1, jitter=0.3, rng=rng, turn=rng.uniform(0, math.tau))
    for x, y in _scatter(rng, 14, 0.85, avoid=[(0.32, 0.36), (-0.38, -0.36)], clear=0.28):
        r = rng.uniform(0.03, 0.055)
        ore.blob((x, y, r * 0.4), r, _vary(rng, (0.1, 0.095, 0.1), 0.12), subdiv=1, jitter=0.3, rng=rng, turn=rng.uniform(0, math.tau))
    ore.done(_tinted("rare_iron_ore", roughness=0.38, metallic=0.6, grain=50.0), smooth=False)
    loose = Batch("iron_stones")
    _pebbles(loose, rng, 22, (0.34, 0.1, 0.05), avoid=[(0.32, 0.36)], clear=0.5)
    loose.done(_tinted("rare_iron_stones", roughness=0.85), smooth=False)


# -----------------------------------------------------------------------------
# Sulphur
# -----------------------------------------------------------------------------

SULPHUR = (1.0, 0.78, 0.0)
SULPHUR_DEEP = (0.9, 0.55, 0.0)


def sulphur():
    """Pale, low rock crusted bright yellow round two small vents, each a
    little cone with a dark mouth ringed by yellow crystals."""
    m = _mats()
    rng = random.Random(13)
    _pad(m["sulphur_ground"], 0.92, fade=0.45, opacity=0.66, round_=True)
    rock = _crusted("rare_sulphur_rock", (0.5, 0.48, 0.42), (0.3, 0.29, 0.25), SULPHUR, cover=0.45, scale=4.0)
    rock2 = _crusted("rare_sulphur_rock_2", (0.44, 0.42, 0.37), (0.27, 0.26, 0.22), SULPHUR, cover=0.6, scale=5.0)
    crevice = paint("rare_sulphur_crevice", (0.4, 0.38, 0.32), (0.3, 0.28, 0.24), scale=5)
    _outcrop(
        [(0.46, 0.42, 0.42, 0.34, 0.7), (-0.36, 0.52, 0.3, 0.26, 0.7), (0.58, -0.34, 0.28, 0.22, 0.7)],
        (rock, rock2, crevice, rock),
        seed=80,
    )
    crust = Batch("sulphur_crust")
    yellow = paint("rare_sulphur_yellow", SULPHUR, SULPHUR_DEEP, scale=14, roughness=0.6)
    for vx, vy, r, h in ((-0.2, -0.14, 0.22, 0.13), (0.22, 0.1, 0.17, 0.1)):
        # A yellow stain round the vent, then its cone and mouth.
        _pad(yellow, r * 1.9, fade=r * 0.9, opacity=0.9, round_=True, at=(vx, vy), z=0.009, name=f"stain_{vx:.2f}")
        cone = cylinder(r, h, (vx, vy, h / 2), rock, verts=18, radius_top=r * 0.32)
        lumpy(cone, strength=0.012, size=0.05, seed=int(vx * 100) + 90)
        cylinder(r * 0.26, 0.012, (vx, vy, h + 0.002), paint("rare_vent_mouth", (0.08, 0.07, 0.05), (0.04, 0.035, 0.03)), verts=14)
        # Crust lumps round the mouth and down the sides.
        for _ in range(26):
            a = rng.uniform(0, math.tau)
            t = rng.uniform(0.25, 1.0)
            d = r * (0.3 + 0.75 * t)
            z = h * (1.0 - t * 0.95)
            crust.blob((vx + d * math.cos(a), vy + d * math.sin(a), z), rng.uniform(0.02, 0.04), _vary(rng, SULPHUR if rng.random() < 0.7 else SULPHUR_DEEP, 0.08), scale=(1.0, 1.0, 0.55), subdiv=1, jitter=0.35, rng=rng)
        for _ in range(10):
            a = rng.uniform(0, math.tau)
            d = r * rng.uniform(0.3, 0.5)
            crust.prism((vx + d * math.cos(a), vy + d * math.sin(a), h * 0.9), (math.cos(a) * 0.6, math.sin(a) * 0.6, 1.0), rng.uniform(0.03, 0.05), 0.008, _vary(rng, SULPHUR, 0.06))
    # Yellow crust on the ground about the rocks.
    for x, y in _scatter(rng, 30, 0.85, avoid=[(0.46, 0.42)], clear=0.4):
        crust.blob((x, y, 0.005), rng.uniform(0.025, 0.05), _vary(rng, SULPHUR, 0.08), scale=(1.0, 0.8, 0.25), subdiv=1, jitter=0.3, rng=rng, turn=rng.uniform(0, math.tau))
    crust.done(_tinted("rare_sulphur_crust", roughness=0.55, grain=60.0, spread=(0.9, 1.06)), smooth=False)


# -----------------------------------------------------------------------------
# Coal
# -----------------------------------------------------------------------------


def coal():
    """A sandstone outcrop with a thick black coal seam through it, and
    heaps of glossy black coal lumps dug out in front."""
    m = _mats()
    rng = random.Random(14)
    _pad(m["coal_dust"], 0.95, fade=0.4, opacity=0.78, round_=True)
    rock = _seam("rare_coal_rock", (0.36, 0.3, 0.22), (0.18, 0.14, 0.1), (0.03, 0.03, 0.035), 0.07, 0.3)
    rock2 = _seam("rare_coal_rock_2", (0.32, 0.27, 0.2), (0.16, 0.13, 0.09), (0.03, 0.03, 0.035), 0.07, 0.3)
    crevice = paint("rare_coal_crevice", (0.2, 0.18, 0.16), (0.12, 0.11, 0.1), scale=5)
    _outcrop(
        [(0.34, 0.36, 0.56, 0.56, 0.7), (-0.28, 0.52, 0.36, 0.44, 0.7), (0.58, -0.22, 0.34, 0.4, 0.7)],
        (rock, rock2, crevice, rock),
        seed=90,
    )
    lumps = Batch("coal")
    for hx, hy, hr, hh, n in ((-0.4, -0.34, 0.24, 0.16, 46), (0.12, -0.56, 0.18, 0.11, 28)):
        for _ in range(n):
            a, d = rng.uniform(0, math.tau), hr * math.sqrt(rng.random())
            z = hh * (1.0 - d / hr) * rng.uniform(0.7, 1.0)
            r = rng.uniform(0.03, 0.05)
            lumps.blob((hx + d * math.cos(a), hy + d * math.sin(a), z), r, _vary(rng, (0.06, 0.06, 0.065), 0.2), subdiv=1, jitter=0.35, rng=rng, turn=rng.uniform(0, math.tau))
    for x, y in _scatter(rng, 18, 0.85, avoid=[(0.34, 0.36), (-0.4, -0.34), (0.12, -0.56)], clear=0.26):
        r = rng.uniform(0.02, 0.04)
        lumps.blob((x, y, r * 0.3), r, _vary(rng, (0.06, 0.06, 0.065), 0.2), subdiv=1, jitter=0.35, rng=rng, turn=rng.uniform(0, math.tau))
    lumps.done(_tinted("rare_coal_lumps", roughness=0.28, grain=40.0, spread=(0.8, 1.2), coat=0.4), smooth=False)


# -----------------------------------------------------------------------------
# Rubber
# -----------------------------------------------------------------------------


def _rubber_tree(rng, x, y, h, bark, cards, latex, cup_mat, wire):
    """A slim rubber tree, tapped: a pale trunk with a spiral cut running
    down to a little spout and a cup tied below it."""
    r = 0.04
    flora.limb((x, y, 0.0), (0.0, 0.0, 1.0), h * 0.82, r, r * 0.55, bark)
    for k in range(4):  # a flared foot
        a = rng.uniform(0, math.tau) + k * math.tau / 4
        flora.limb((x + math.cos(a) * r * 0.3, y + math.sin(a) * r * 0.3, 0.1), (math.cos(a), math.sin(a), -0.5), 0.12, r * 0.55, r * 0.15, bark, verts=6)
    tips = []
    turn = rng.uniform(0, math.tau)
    for k in range(4):
        a = turn + math.tau * k / 4 + rng.uniform(-0.4, 0.4)
        z = h * rng.uniform(0.55, 0.72)
        d = Vector((math.cos(a) * 0.75, math.sin(a) * 0.75, 1.0)).normalized()
        length = h * rng.uniform(0.2, 0.28)
        flora.limb((x, y, z), tuple(d), length, 0.016, 0.007, bark)
        tips.append(Vector((x, y, z)) + d * length)
    # A loose crown: a cluster of big glossy leaves on each branch.
    flora.crown(cards, rng, (x, y, h - 0.12), (0.13, 0.13, 0.11), 150, 0.085)
    for tip in tips:
        flora.crown(cards, rng, tuple(tip + Vector((0.0, 0.0, 0.03))), (0.13, 0.13, 0.09), 130, 0.085)
    # The cut faces the camera (toward -X/-Y), running down half round.
    face = math.radians(225)
    pts = []
    for k in range(9):
        t = k / 8
        a = face + math.radians(80) - math.radians(160) * t
        pts.append(Vector((x + math.cos(a) * (r + 0.002), y + math.sin(a) * (r + 0.002), 0.56 - 0.16 * t)))
    latex.tube(pts, [0.008] * len(pts), (0.95, 0.93, 0.85), sides=4)
    # The spout, a drip, the cup and the wire it hangs from.
    tip = Vector((x + math.cos(face) * (r + 0.015), y + math.sin(face) * (r + 0.015), 0.4))
    latex.tube([pts[-1], tip], [0.005, 0.004], (0.6, 0.6, 0.62), sides=4)
    cx, cy = x + math.cos(face) * (r + 0.035), y + math.sin(face) * (r + 0.035)
    cylinder(0.03, 0.04, (cx, cy, 0.3), cup_mat, verts=14, radius_top=0.036)
    cylinder(0.031, 0.004, (cx, cy, 0.318), paint("rare_latex", (0.95, 0.94, 0.88), (0.86, 0.85, 0.8), roughness=0.3), verts=14)
    ring(r + 0.004, 0.003, (x, y, 0.335), wire, segments=16)


def rubber():
    """A small grove of four slim rubber trees on leaf litter, each tapped
    with a spiral cut and a cup tied below it."""
    m = _mats()
    rng = random.Random(15)
    _pad(m["litter"], 0.95, fade=0.35, opacity=0.78, round_=True)
    bark = flora.bark("rare_rubber_bark", (0.6, 0.56, 0.48), (0.34, 0.31, 0.26), scale=18.0)
    cards = flora.Cards("rubber_leaves", flora.leaves("rare_rubber_leaf", (0.12, 0.3, 0.06), (0.03, 0.11, 0.02)))
    latex = Batch("latex")
    cup = paint("rare_cup", (0.42, 0.26, 0.15), (0.28, 0.17, 0.09), scale=10)
    for x, y, h in ((0.46, 0.42, 1.42), (-0.4, 0.42, 1.28), (0.42, -0.4, 1.22), (-0.12, -0.12, 1.1)):
        _rubber_tree(rng, x, y, h, bark, cards, latex, cup, m["iron"])
    cards.finish()
    latex.done(_tinted("rare_latex_cut", roughness=0.4, spread=(0.95, 1.02)))
    fallen = Batch("fallen_leaves")
    for x, y in _scatter(rng, 40, 0.85):
        fallen.blob((x, y, 0.004), rng.uniform(0.025, 0.04), _vary(rng, (0.42, 0.3, 0.12), 0.2), scale=(1.6, 0.8, 0.12), subdiv=1, turn=rng.uniform(0, math.tau))
    fallen.done(_tinted("rare_fallen", roughness=0.9))


# -----------------------------------------------------------------------------
# Uranium
# -----------------------------------------------------------------------------

YELLOW_GREEN = (0.5, 0.74, 0.04)


def uranium():
    """Grey rock crusted in patches with a yellow-green mineral, flakes of
    it in the gravel round about."""
    m = _mats()
    rng = random.Random(16)
    _pad(m["grey_gravel"], 0.92, fade=0.45, opacity=0.66, round_=True)
    rock = _crusted("rare_uranium_rock", (0.24, 0.25, 0.27), (0.1, 0.105, 0.115), YELLOW_GREEN, cover=0.42, scale=5.0)
    rock2 = _crusted("rare_uranium_rock_2", (0.21, 0.22, 0.24), (0.09, 0.095, 0.1), YELLOW_GREEN, cover=0.6, scale=6.0)
    crevice = paint("rare_uranium_crevice", (0.16, 0.16, 0.17), (0.1, 0.1, 0.11), scale=5)
    _outcrop(
        [(0.32, 0.34, 0.52, 0.48, 0.75), (-0.3, 0.5, 0.32, 0.32, 0.75), (0.54, -0.26, 0.32, 0.3, 0.75), (-0.22, -0.28, 0.22, 0.15, 0.7)],
        (rock, rock2, crevice, rock),
        seed=100,
    )
    flakes = Batch("uranium_crust")
    for x, y in _scatter(rng, 34, 0.85, avoid=[(0.32, 0.34)], clear=0.42):
        flakes.blob((x, y, 0.006), rng.uniform(0.025, 0.05), _vary(rng, YELLOW_GREEN, 0.12), scale=(1.0, 0.8, 0.3), subdiv=1, jitter=0.35, rng=rng, turn=rng.uniform(0, math.tau))
    flakes.done(_tinted("rare_uranium_flakes", roughness=0.7, grain=60.0), smooth=False)
    loose = Batch("uranium_stones")
    _pebbles(loose, rng, 26, (0.24, 0.25, 0.27), avoid=[(0.32, 0.34)], clear=0.5)
    loose.done(_tinted("rare_uranium_stones", roughness=0.85), smooth=False)


# -----------------------------------------------------------------------------
# Hidden
# -----------------------------------------------------------------------------


def hidden():
    """What a site looks like before its age: a plain patch of grey rocks
    and rubble on dusty ground, no colour, nothing worked."""
    m = _mats()
    rng = random.Random(17)
    _pad(m["dusty"], 0.9, fade=0.45, opacity=0.62, round_=True)
    stone = paint("rare_plain_stone", (0.34, 0.34, 0.33), (0.18, 0.18, 0.18), scale=6)
    for i, (x, y, r) in enumerate(((0.34, 0.3, 0.19), (-0.3, 0.42, 0.14), (0.42, -0.3, 0.13), (-0.08, -0.12, 0.11))):
        rock = sphere(r, (x, y, r * 0.35), stone, scale=(1.2, 1.0, 0.7), subdiv=3)
        lumpy(rock, strength=r * 0.35, size=r * 1.2, seed=110 + i)
    rubble = Batch("rubble")
    _pebbles(rubble, rng, 70, (0.33, 0.33, 0.32), r=(0.015, 0.045), spread=0.14)
    rubble.done(_tinted("rare_rubble", roughness=0.88), smooth=False)


# name -> (builder, height in tiles, portrait framing (target, size,
# elevation) or None).
RARES = {
    "rare_horses": (horses, 0.62, ((0.0, 0.05, 0.25), 1.47, 20)),
    "rare_salt": (salt, 0.4, ((0.1, 0.1, 0.06), 1.51, 32)),
    "rare_spices": (spices, 0.4, ((-0.05, -0.05, 0.14), 1.43, 30)),
    "rare_copper": (copper, 0.62, ((0.1, 0.1, 0.2), 1.47, 24)),
    "rare_marble": (marble, 0.58, ((0.05, 0.05, 0.2), 1.47, 24)),
    "rare_papyrus": (papyrus, 1.4, ((0.1, 0.1, 0.62), 1.60, 12)),
    "rare_furs": (furs, 0.62, ((0.0, 0.05, 0.24), 1.43, 20)),
    "rare_cotton": (cotton, 0.45, ((0.0, 0.0, 0.18), 1.39, 30)),
    "rare_gems": (gems, 0.62, ((0.05, 0.05, 0.2), 1.34, 24)),
    "rare_wine": (wine, 0.48, ((0.0, 0.0, 0.2), 1.43, 26)),
    "rare_silk": (silk, 0.72, ((0.0, 0.0, 0.26), 1.47, 24)),
    "rare_iron": (iron, 0.6, ((0.1, 0.1, 0.2), 1.47, 24)),
    "rare_sulphur": (sulphur, 0.42, ((0.05, 0.05, 0.12), 1.43, 28)),
    "rare_coal": (coal, 0.62, ((0.1, 0.1, 0.2), 1.47, 24)),
    "rare_rubber": (rubber, 1.5, ((0.05, 0.05, 0.7), 1.64, 10)),
    "rare_uranium": (uranium, 0.55, ((0.1, 0.1, 0.18), 1.47, 24)),
    "rare_hidden": (hidden, 0.3, None),
}


def ancient_ruins():
    """Two surviving columns of a portico and the stump of a third.
    The open side faces the camera, with a small brass-bound coffer."""
    chalk = paint("ruin_chalk", (0.87, 0.76, 0.53), (0.53, 0.43, 0.31), scale=9)
    worn = paint("ruin_worn", (0.62, 0.52, 0.37), (0.33, 0.29, 0.24), scale=7)
    moss = paint("ruin_moss", (0.18, 0.29, 0.07), (0.04, 0.11, 0.02))
    brass = paint("ruin_brass", (1.0, 0.57, 0.075), roughness=0.35, metallic=0.35)
    cedar = paint("ruin_cedar", (0.43, 0.09, 0.025), (0.19, 0.04, 0.01))
    fading_pad(1.12, 1.1, moss, round_=True)
    for i in range(3):
        for j in range(3):
            if (i, j) != (0, 0):
                box((0.54, 0.54, 0.14), (0.56 * (i - 1), 0.56 * (j - 1), 0.08), worn)
    for x, y, drums in [(-0.53, 0.53, 4), (0.53, 0.53, 4), (0.53, -0.53, 1)]:
        box((0.5, 0.5, 0.15), (x, y, 0.22), chalk)
        cylinder(0.226, 0.12, (x, y, 0.35), worn)
        for n in range(drums):
            cylinder(0.175, 0.292, (x, y, 0.56 + n * 0.3), chalk, smooth=False)
        if drums == 4:
            cylinder(0.23, 0.12, (x, y, 1.67), chalk)
            box((0.48, 0.48, 0.14), (x, y, 1.8), worn)
    box((1.67, 0.42, 0.24), (0, 0.53, 1.99), chalk)
    box((1.39, 0.49, 0.09), (0.11, 0.53, 2.15), worn)
    box((0.21, 0.05, 0.21), (0, 0.308, 1.99), brass, rot=(0, 0.785, 0))
    for x, y, z in [(-0.48, 0.43, 2.13), (-0.6, 0.36, 2.02), (0.48, -0.62, 0.71),
                    (0.55, -0.5, 0.18), (-0.62, 0.32, 0.27)]:
        box((0.23, 0.18, 0.105), (x, y, z), moss, rot=(0, 0.24, 0.25))
    cylinder(0.16, 0.43, (-0.57, -0.55, 0.17), chalk, rot=(0.15, math.pi / 2, 0.46))
    box((0.52, 0.38, 0.33), (-0.12, -0.17, 0.32), cedar)
    for x in (-0.31, 0.07):
        box((0.055, 0.4, 0.35), (x, -0.17, 0.32), brass)
    box((0.54, 0.4, 0.048), (-0.12, -0.17, 0.395), brass)
