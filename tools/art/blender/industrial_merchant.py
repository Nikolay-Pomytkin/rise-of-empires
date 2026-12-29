"""The Industrial era's merchant (about 1850-1910), one look for every
culture: see merchant.py, and render_all.py, "Eras". `render_all` renders
`UNITS["merchant"]` as the sheet `merchant_industrial` (the plain merchant's
animations, bounds, scale and bust) and `LOOKS["merchant_camp"]` as the
static sprite `merchant_camp_industrial`. Every design here is generic.

`Pedlar`: the plain merchant's rig and motion (`merchant.Merchant`: the
laden walk, the idle, the row) dressed as a travelling salesman of the
railway age: a black bowler with a team band, a walrus moustache and
mutton chops, a white wing collar and a team necktie, a frock coat of
grey-olive check over a buff waistcoat with a watch chain, a team pocket
square, charcoal trousers and black boots. On his back a frame stacked with
leather sample trunks, a chestnut one at the foot and a black one over it,
which, with a hatbox on top, is under a roped team oilcloth cover; a
furled umbrella is strapped up its right side, its crook over the load,
and a hurricane lamp swings at its left. A walking cane with a crook takes
the staff's place in his right hand, planted as the staff is
(`_Laden._place_staff`: the hand holds its top); his left is on a strap.

`camp`: a pedlar's booth, about a tile across, no people: a timber kiosk
painted in the team colour with cream trim under a lean-to roof of
corrugated iron, a stovepipe through it; across its front a team
signboard over a serving hatch, its shutter propped up and its counter let
down with brass scales, sweet jars and tins on it, shelves of goods inside;
a display window and an enamel sign on its side; crates of apples, a
barrel and sacks before it, a sack truck with a crate, his trunk and team
bundle off his back, and a gas lamp at the corner.

Team colour: the hat band, the necktie, the pocket square and the
oilcloth; at the booth its boarding, the shutter, the signboard and his
bundle.

Materials are named `indmerch_*` (`kit.paint` keeps one material per name).
"""

import math
import random

import bpy
from mathutils import Matrix, Vector

import industrial
from industrial_units import _brim, _dome
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere, tint
from merchant import Merchant, _bundle, _lashing, _scales
# Keep the base rig private. The era registry looks for Citizen in each
# module and must find the worker defined in industrial_citizen.
from models import BM, Citizen as _Citizen, _barrel, _crate, _root, _sack

# Materials ---------------------------------------------------------------------


def _check(name, base, shade, line, period=0.034, width=0.28, weight=0.42, scale=8.0):
    """A woven check: `paint`'s cloth crossed by darker `line`s every
    `period` along each axis of the part (so it runs round a sleeve as well
    as down it), darkest where two lines cross."""
    mat = paint(name, base, shade, scale=scale)
    if mat.get("checked"):
        return mat
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    bsdf = nodes["Principled BSDF"]
    ramp = next(n for n in nodes if n.type == "VALTORGB")
    coord = next(n for n in nodes if n.type == "TEX_COORD")
    axes = nodes.new("ShaderNodeSeparateXYZ")
    links.new(coord.outputs["Object"], axes.inputs[0])
    total = None
    for axis in ("X", "Y", "Z"):
        steps = []
        for op, value in (("MULTIPLY", 1.0 / period), ("FRACT", None), ("LESS_THAN", width)):
            node = nodes.new("ShaderNodeMath")
            node.operation = op
            if value is not None:
                node.inputs[1].default_value = value
            steps.append(node)
        links.new(axes.outputs[axis], steps[0].inputs[0])
        links.new(steps[0].outputs[0], steps[1].inputs[0])
        links.new(steps[1].outputs[0], steps[2].inputs[0])
        if total is None:
            total = steps[2]
        else:
            add = nodes.new("ShaderNodeMath")
            add.operation = "ADD"
            links.new(total.outputs[0], add.inputs[0])
            links.new(steps[2].outputs[0], add.inputs[1])
            total = add
    amount = nodes.new("ShaderNodeMath")
    amount.operation = "MULTIPLY"
    amount.use_clamp = True
    amount.inputs[1].default_value = weight
    links.new(total.outputs[0], amount.inputs[0])
    mix = nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    a = next(s for s in mix.inputs if s.name == "A" and s.type == "RGBA")
    b = next(s for s in mix.inputs if s.name == "B" and s.type == "RGBA")
    out = next(s for s in mix.outputs if s.type == "RGBA")
    links.new(amount.outputs[0], mix.inputs[0])
    links.new(ramp.outputs["Color"], a)
    b.default_value = (*line, 1.0)
    links.new(out, bsdf.inputs["Base Color"])
    mat["checked"] = 1
    return mat


def clear(name, colour=(0.82, 0.88, 0.9), alpha=0.25, roughness=0.08):
    """Clear glass or film: what stands behind it shows through, tinted a
    little and catching the sky."""
    mat = bpy.data.materials.get(name)
    if mat is not None:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*colour, 1.0)
    bsdf.inputs["Roughness"].default_value = roughness
    bsdf.inputs["Alpha"].default_value = alpha
    if hasattr(mat, "surface_render_method"):
        mat.surface_render_method = "DITHERED"
    if hasattr(mat, "use_transparent_shadow"):
        mat.use_transparent_shadow = True
    mat["team"] = 0
    return mat


def mats():
    """The pedlar's clothes and load, on top of the buildings' palette."""
    m = BM()
    m.update(
        {
            "coat": _check("indmerch_tweed", (0.44, 0.43, 0.34), (0.32, 0.31, 0.24), (0.2, 0.15, 0.1), width=0.22, weight=0.36),
            "facing": paint("indmerch_lapel", (0.3, 0.26, 0.21), (0.2, 0.17, 0.13), scale=10),
            "waistcoat": paint("indmerch_waistcoat", (0.74, 0.6, 0.34), (0.56, 0.43, 0.21), scale=10),
            "shirt": paint("indmerch_shirt", (0.94, 0.93, 0.89), (0.82, 0.81, 0.77), scale=8),
            "trousers": paint("indmerch_trousers", (0.21, 0.21, 0.23), (0.13, 0.13, 0.14), scale=9),
            "boots": paint("indmerch_boots", (0.07, 0.06, 0.055), (0.035, 0.03, 0.03), scale=8, roughness=0.38),
            "sole": paint("indmerch_sole", (0.17, 0.12, 0.09), (0.1, 0.07, 0.05), scale=8),
            "felt": paint("indmerch_bowler", (0.075, 0.07, 0.066), (0.035, 0.032, 0.03), scale=10, roughness=0.55),
            "whiskers": paint("indmerch_whiskers", (0.2, 0.12, 0.07), (0.11, 0.065, 0.035), scale=14),
            "gold": paint("indmerch_gold", (0.96, 0.78, 0.34), (0.72, 0.52, 0.18), roughness=0.3, metallic=0.75),
            "tan": paint("indmerch_trunk_tan", (0.5, 0.3, 0.15), (0.34, 0.19, 0.09), scale=9, roughness=0.55),
            "black_trunk": paint("indmerch_trunk_black", (0.16, 0.13, 0.11), (0.08, 0.065, 0.055), scale=9, roughness=0.45),
            "strap": paint("indmerch_strap", (0.21, 0.13, 0.08), (0.13, 0.08, 0.04), scale=10, roughness=0.6),
            "brass": paint("indmerch_brass", (0.86, 0.66, 0.3), (0.62, 0.44, 0.16), roughness=0.35, metallic=0.6),
            "oilcloth": paint("indmerch_oilcloth", (0, 0, 0), team=True, roughness=0.32),
            "pack_frame": paint("indmerch_pack_frame", (0.44, 0.3, 0.17), (0.29, 0.18, 0.09), scale=12),
            "umbrella": paint("indmerch_umbrella", (0.1, 0.1, 0.11), (0.045, 0.045, 0.05), scale=12, roughness=0.6),
            "malacca": paint("indmerch_malacca", (0.58, 0.38, 0.2), (0.4, 0.24, 0.11), scale=12, roughness=0.35),
            "cane": paint("indmerch_cane", (0.2, 0.11, 0.06), (0.11, 0.055, 0.03), scale=12, roughness=0.3),
            "silver": paint("indmerch_silver", (0.84, 0.84, 0.82), (0.62, 0.62, 0.6), roughness=0.25, metallic=0.8),
            "tin": paint("indmerch_tin", (0.6, 0.6, 0.58), (0.42, 0.42, 0.4), roughness=0.4, metallic=0.6),
            "globe": paint("indmerch_lamp_glass", (0.8, 0.82, 0.74), (0.62, 0.64, 0.58), roughness=0.15),
        }
    )
    return m


# Pieces of a laden merchant, shared with the Modern one ------------------------


def sleeved_arms(rig, sleeve, skin, cuff, upper_r=(0.042, 0.037), lower_r=(0.037, 0.032)):
    """Arms that bend at the elbow, sleeved to the wrist with a `cuff`
    showing, the hands as the citizen's (`HAND` and the elbow's reach)."""
    upper, lower = rig.ELBOW, rig.FOREARM - 0.005
    rig.arms, rig.elbows = [], []
    for side in (-1, 1):
        p = empty(f"shoulder{side}", (0, rig.SHOULDER_Y * side, rig.SHOULDER_Z), parent=rig.body)
        e = empty(f"elbow{side}", (0, 0, -upper), parent=p)
        cylinder(upper_r[1], upper, (0, 0, -upper / 2 + 0.005), sleeve, verts=12, radius_top=upper_r[0], parent=p)
        sphere(upper_r[1] - 0.001, (0, 0, 0), sleeve, parent=e)  # the elbow, so a bend leaves no gap
        cylinder(lower_r[1], lower - 0.07, (0, 0, -(lower - 0.07) / 2), sleeve, verts=12, radius_top=lower_r[0], parent=e)
        ring(lower_r[1] - 0.002, 0.009, (0, 0, -(lower - 0.074)), cuff, parent=e)
        cylinder(0.023, 0.06, (0, 0, -(lower - 0.055)), skin, verts=10, parent=e)  # wrist
        sphere(0.032, (0.003, 0, -lower), skin, scale=(0.75, 0.55, 1.3), parent=e)  # hand
        sphere(0.013, (0.024, -0.01 * side, -lower + 0.017), skin, scale=(1.0, 1.0, 1.3), parent=e)  # thumb
        rig.arms.append(p)
        rig.elbows.append(e)


def front_shell(mb, mat, radius, z0, z1, y0, y1, out, thick=0.004, rows=6, cols=5):
    """A thin panel lying on the front of the body (+X), whose radius at a
    height is `radius(z)`: from z0 to z1, between `y0(k)` and `y1(k)` (k
    from 0 at z0 to 1 at z1), `out` off the surface."""
    loops = []
    for i in range(rows + 1):
        k = i / rows
        z = z0 + (z1 - z0) * k
        r = radius(z) + out
        a, b = y0(k), y1(k)
        outer, inner = [], []
        for j in range(cols + 1):
            ang = math.asin(max(-0.95, min(0.95, (a + (b - a) * j / cols) / r)))
            outer.append((r * math.cos(ang), r * math.sin(ang), z))
            inner.append(((r - thick) * math.cos(ang), (r - thick) * math.sin(ang), z))
        loops.append(outer + inner[::-1])
    mb.loft(loops, mat, smooth=True)


def on_front(radius, y, z, out=0.0):
    """The point on the front of the body at (y, z), `out` off it."""
    r = radius(z) + out
    ang = math.asin(max(-0.95, min(0.95, y / r)))
    return (r * math.cos(ang), r * math.sin(ang), z)


class _Laden(Merchant):
    """`merchant.Merchant` with the load, the stick and the clothes left to
    an era: `_mats()`, `_pack(m, parent, loc)` (returning the pack's empty,
    which settles each step, and a thing hung on it that swings) and
    `_stick(m, parent)` (built along +Z from its foot, its grip toward +X).
    The walk, the idle and the row are the plain merchant's. The stick is
    shorter than his staff, so the right hand holds it at `GRIP` (in the
    stick's frame) wherever the staff's hand would be, and it leans along
    the line from its foot to that hand."""

    GRIP = (0.0, 0.0, 0.8)

    def __init__(self):
        self.m = self._mats()
        self.coat = self.m["coat"]
        _Citizen.__init__(self, "european", boat=True)
        m = self.m
        # His pack rides in the stern while he rows: clear the citizen's
        # stern thwart and the sack and keg on it (as the plain merchant).
        for part in [p for p in self.boat if p.location.x < -0.38]:
            self.boat.remove(part)
            for obj in (*part.children_recursive, part):
                bpy.data.objects.remove(obj, do_unlink=True)
        self.pack, self.kettle = self._pack(m, self.body, (-0.19, 0, 0.6))
        self._straps(m)
        self.staff = empty("staff", parent=self.root)
        self._stick(m, self.staff)
        self.pose("idle", 0.0)

    def _straps(self, m):
        straps = MeshBuilder("straps")
        for s in (-1, 1):
            straps.tube(
                [
                    (-0.19, 0.11 * s, 1.1),
                    (-0.08, 0.105 * s, 1.135),
                    (0.03, 0.1 * s, 1.12),
                    (0.105, 0.09 * s, 1.04),
                    (0.128, 0.095 * s, 0.93),
                    (0.116, 0.115 * s, 0.85),
                    (0.0, 0.135 * s, 0.79),
                    (-0.13, 0.125 * s, 0.7),
                    (-0.195, 0.12 * s, 0.64),
                ],
                0.013,
                m["strap"],
                sides=5,
            )
        straps.finish(parent=self.body)

    def _place_staff(self, tip, hand):
        """The stick's foot at `tip`, leaning toward `hand`, its grip turned
        forward, and the right hand on its grip."""
        tip = Vector(tip)
        d = (Vector(hand) - tip).normalized()
        ahead = Vector((1.0, 0.0, 0.0))
        x = (ahead - d * ahead.dot(d)).normalized()
        turn = Matrix((x, d.cross(x), d)).transposed()
        self.staff.location = tip
        self.staff.rotation_mode = "QUATERNION"
        self.staff.rotation_quaternion = turn.to_quaternion()
        self._arm_to(-1, tip + turn @ Vector(self.GRIP))


def _hurricane_lamp(m, parent, loc):
    """A hurricane lamp hanging by its bail from `loc` (its empty swings):
    a tin font, a glass globe in a wire guard and a tin cap."""
    hook = empty("lamp", loc, parent=parent)
    ring(0.024, 0.0032, (0, 0, -0.026), m["tin"], rot=(math.pi / 2, 0, 0), parent=hook, segments=14)  # bail
    cylinder(0.026, 0.022, (0, 0, -0.058), m["tin"], verts=12, radius_top=0.012, parent=hook)  # cap
    sphere(0.027, (0, 0, -0.096), m["globe"], scale=(1.0, 1.0, 1.25), parent=hook)
    for z in (-0.084, -0.108):
        ring(0.026, 0.0025, (0, 0, z), m["tin"], parent=hook, segments=12)  # guard
    for s in (-1, 1):  # the side tubes
        cylinder(0.0045, 0.07, (0, 0.031 * s, -0.098), m["tin"], verts=6, parent=hook)
    cylinder(0.033, 0.03, (0, 0, -0.14), m["tin"], verts=14, radius_top=0.03, parent=hook)  # font
    ring(0.033, 0.004, (0, 0, -0.155), m["tin"], parent=hook, segments=14)
    return hook


def _trunk(m, mat, x0, x1, y0, y1, z0, z1, parent, handle=True, lock=True):
    """A leather sample trunk: its body, a darker lid seam, two straps
    round it with brass buckles, brass corners, a lock and an end handle,
    the face toward -X the one that shows."""
    cx, cy, cz = (x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2
    w, d, h = x1 - x0, y1 - y0, z1 - z0
    box((w, d, h), (cx, cy, cz), mat, parent=parent)
    box((w + 0.006, d + 0.006, 0.012), (cx, cy, z1 - h * 0.22), tint(mat, 0.7), parent=parent, bevel=False)  # lid seam
    for y in (cy - d * 0.27, cy + d * 0.27):
        box((w + 0.01, 0.028, h + 0.008), (cx, y, cz), m["strap"], parent=parent, bevel=False)
        box((0.008, 0.034, 0.03), (x0 - 0.006, y, z1 - h * 0.35), m["brass"], parent=parent, bevel=False)  # buckle
    for y in (y0, y1):
        for z in (z0, z1):
            box((0.03, 0.03, 0.03), (x0 + 0.01, y + (0.01 if y == y0 else -0.01), z + (0.01 if z == z0 else -0.01)), m["brass"], parent=parent)
    if lock:
        box((0.008, 0.04, 0.036), (x0 - 0.004, cy, z1 - h * 0.3), m["brass"], parent=parent, bevel=False)
    if handle:
        mb = MeshBuilder("trunk_handle")
        mb.tube([(cx - 0.05, y0, cz + 0.02), (cx - 0.04, y0 - 0.02, cz + 0.035), (cx + 0.04, y0 - 0.02, cz + 0.035), (cx + 0.05, y0, cz + 0.02)], 0.007, m["strap"], sides=5)
        mb.finish(parent=parent)


def _umbrella(m, parent, loc, length=1.0):
    """A furled umbrella standing at `loc` (its ferrule), `length` to the
    top of its crook: the black canopy rolled tight round the stick, a tab
    round it, and a malacca crook opening toward -X."""
    x, y, z = loc
    L = length
    cylinder(0.004, 0.08 * L, (x, y, z + 0.04 * L), m["silver"], verts=6, radius_top=0.005, parent=parent)  # ferrule
    cylinder(0.007, 0.52 * L, (x, y, z + 0.34 * L), m["umbrella"], verts=10, radius_top=0.024, parent=parent)
    cylinder(0.024, 0.1 * L, (x, y, z + 0.65 * L), m["umbrella"], verts=10, radius_top=0.009, parent=parent)
    box((0.006, 0.052, 0.022), (x, y, z + 0.52 * L), m["umbrella"], parent=parent)  # the tab
    sphere(0.005, (x - 0.026, y, z + 0.52 * L), m["silver"], subdiv=1, parent=parent)  # its stud
    top = z + L - 0.082
    cylinder(0.006, top - (z + 0.7 * L), (x, y, (top + z + 0.7 * L) / 2), m["silver"], verts=6, parent=parent)
    mb = MeshBuilder("umbrella_crook")
    mb.tube([(x, y, top - 0.01), (x, y, top + 0.04), (x - 0.012, y, top + 0.07), (x - 0.04, y, top + 0.082), (x - 0.068, y, top + 0.07), (x - 0.078, y, top + 0.042), (x - 0.074, y, top + 0.025)], 0.0095, m["malacca"], sides=7)
    mb.finish(parent=parent)


def pack(m, parent, loc=(0, 0, 0), tilt=-0.08):
    """The pedlar's pack (see the module's docstring): a frame with a shelf,
    a chestnut trunk on it and a black one over that, the upper trunk and a
    hatbox under a team oilcloth roped over them, an umbrella up the right
    side and a hurricane lamp (returned, to swing) on the left. Built
    against the frame's uprights at x = 0, the load toward -X, the shelf at
    z = 0, leaning back by `tilt`. Returns (pack empty, lamp)."""
    p = empty("pack", loc, parent=parent)
    p.rotation_euler = (0, tilt, 0)
    wood = m["pack_frame"]
    top = 0.9
    for y in (-0.135, 0.135):
        box((0.032, 0.03, top), (0, y, top / 2), wood, parent=p)
        cylinder(0.02, 0.02, (0, y, top + 0.01), m["brass"], verts=10, parent=p)  # caps
    for z in (0.06, 0.42, top - 0.06):
        box((0.026, 0.3, 0.026), (0.004, 0, z), wood, parent=p)
    box((0.3, 0.33, 0.026), (-0.14, 0, 0.0), wood, parent=p)  # the shelf
    for y in (-0.135, 0.135):
        mb = MeshBuilder("brace")
        mb.tube([(-0.27, y, 0.01), (-0.01, y, 0.3)], 0.01, wood, sides=5)
        mb.finish(parent=p)
    # The sample trunks: chestnut below, black above.
    _trunk(m, m["tan"], -0.3, -0.02, -0.2, 0.2, 0.013, 0.32, p)
    _trunk(m, m["black_trunk"], -0.29, -0.03, -0.18, 0.18, 0.32, 0.58, p, handle=False, lock=False)
    # The oilcloth over the upper trunk and the hatbox on it, its hem a
    # little above the trunk's foot so the black one shows below it.
    x0, x1, y0, y1, z0, z1 = -0.305, -0.015, -0.197, 0.197, 0.38, 0.62
    cloth = m["oilcloth"]
    _bundle((x1 - x0, y1 - y0, z1 - z0), ((x0 + x1) / 2, 0, (z0 + z1) / 2), cloth, parent=p, soft=0.03)
    hx, hr, hh = -0.16, 0.148, 0.2
    cap_r, cap_h = hr - 0.008, (hr - 0.008) * 0.36
    cylinder(hr, hh, (hx, 0, z1 - 0.03 + hh / 2), cloth, verts=28, radius_top=cap_r, parent=p)
    cap_z = z1 - 0.03 + hh
    sphere(cap_r, (hx, 0, cap_z), cloth, scale=(1.0, 1.0, 0.36), parent=p)
    for side in (-1, 1):  # folds where the cloth falls from the hatbox
        fold = sphere(0.05, (hx + 0.02 * side, side * 0.16, z1 - 0.01), cloth, scale=(1.6, 0.5, 0.9), parent=p)
        fold.rotation_euler = (0, 0.3 * side, 0)
    lash = MeshBuilder("lashing")
    _lashing(m, lash, x0, x1, y0, y1, z0, z1, "z", 0.45)
    # Two ropes over the hatbox, crossing on its lid.
    for ang in (0.0, math.pi / 2):
        c, s = math.cos(ang), math.sin(ang)
        pts = [(-(hr + 0.006), z1 - 0.02), (-(hr + 0.004), cap_z - 0.02)]
        for k in range(9):
            phi = math.pi * (1 - k / 8)
            pts.append(((cap_r + 0.006) * math.cos(phi), cap_z + (cap_h + 0.006) * math.sin(phi)))
        pts += [(hr + 0.004, cap_z - 0.02), (hr + 0.006, z1 - 0.02)]
        lash.tube([(hx + c * u, s * u, zz) for u, zz in pts], 0.008, m["rope"], sides=5)
    lash.finish(parent=p)
    # A furled umbrella strapped up the right side, its crook over the load.
    _umbrella(m, p, (-0.035, -0.228, 0.06), length=1.0)
    for z in (0.2, 0.5):
        ring(0.03, 0.006, (-0.035, -0.228, z), m["strap"], parent=p, segments=12)
    # A hurricane lamp on an iron hook from the left upright.
    lamp = _hurricane_lamp(m, p, (-0.08, 0.262, 0.68))
    hook = MeshBuilder("lamp_hook")
    hook.tube([(0.0, 0.135, 0.68), (-0.05, 0.2, 0.69), (-0.08, 0.262, 0.69), (-0.08, 0.262, 0.67)], 0.005, m["tin"], sides=5)
    hook.finish(parent=p)
    return p, lamp


def _cane(m, parent):
    """A walking cane of dark wood with a brass ferrule, a silver collar
    and a crook, built along +Z from its foot, the crook toward +X."""
    cylinder(0.0105, 0.04, (0, 0, 0.02), m["brass"], verts=8, radius_top=0.0115, parent=parent)
    cylinder(0.0115, 0.74, (0, 0, 0.41), m["cane"], verts=8, radius_top=0.012, parent=parent)
    ring(0.0125, 0.004, (0, 0, 0.775), m["silver"], parent=parent, segments=10)
    mb = MeshBuilder("cane_crook")
    mb.tube([(0, 0, 0.77), (0, 0, 0.8), (0.01, 0, 0.828), (0.035, 0, 0.842), (0.062, 0, 0.83), (0.078, 0, 0.802), (0.08, 0, 0.775)], 0.0115, m["cane"], sides=8)
    mb.finish(parent=parent)


class Pedlar(_Laden):
    """The Industrial merchant (see the module's docstring)."""

    # The hand on the crook's top.
    GRIP = (0.036, 0.0, 0.8)

    def _mats(self):
        return mats()

    def _pack(self, m, parent, loc):
        return pack(m, parent, loc)

    def _stick(self, m, parent):
        _cane(m, parent)

    # Clothes ----------------------------------------------------------------

    @staticmethod
    def _coat_r(z):
        """The coat's radius at a height, over the chest."""
        return 0.127 + (z - 0.78) / 0.3 * (0.116 - 0.127)

    def _torso(self, m):
        m = self.m
        b, coat, R = self.body, self.coat, self._coat_r
        # Trousers round the seat, under the skirts.
        cylinder(0.128, 0.18, (0, 0, 0.73), m["trousers"], verts=20, radius_top=0.122, parent=b)
        sphere(0.127, (0, 0, 0.665), m["trousers"], scale=(0.96, 1.0, 0.5), parent=b)
        # The frock coat: skirts to the knee, the body and shoulders.
        cylinder(0.168, 0.36, (0, 0, 0.62), coat, verts=28, radius_top=0.132, parent=b)
        ring(0.166, 0.009, (0, 0, 0.445), m["facing"], parent=b, segments=28)
        box((0.008, 0.012, 0.35), (0.152, 0, 0.622), m["facing"], rot=(0, -0.1, 0), parent=b, bevel=False)  # the skirts' front edges
        cylinder(0.127, 0.3, (0, 0, 0.93), coat, verts=24, radius_top=0.116, parent=b)
        sphere(0.121, (0, 0, 1.055), coat, scale=(0.82, 1.42, 0.42), parent=b)
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        # Pocket flaps on the hips.
        for side in (-1, 1):
            a = 0.62 * side
            box((0.012, 0.075, 0.022), (0.144 * math.cos(a), 0.144 * math.sin(a), 0.72), coat, rot=(0, -0.1, a), parent=b)
        # Through the coat's V the buff waistcoat, its own V showing the
        # shirt front and the team necktie; dark lapels along the coat's V.
        mb = MeshBuilder("waistcoat")
        front_shell(mb, m["waistcoat"], R, 0.815, 1.08, lambda k: -0.004 - 0.06 * k, lambda k: 0.004 + 0.06 * k, 0.002)
        front_shell(mb, m["shirt"], R, 0.985, 1.08, lambda k: -0.004 - 0.03 * k, lambda k: 0.004 + 0.03 * k, 0.005, rows=3, cols=3)
        for s in (-1, 1):
            front_shell(mb, m["facing"], R, 0.8, 1.085, lambda k, s=s: s * (0.004 + 0.062 * k), lambda k, s=s: s * (0.028 + 0.066 * k), 0.004, rows=6, cols=2)
        front_shell(mb, m["team"], R, 0.995, 1.07, lambda k: -0.01 + 0.004 * k, lambda k: 0.01 - 0.004 * k, 0.008, rows=3, cols=2)  # the tie
        mb.finish(parent=b)
        sphere(0.012, on_front(R, 0.0, 1.077, 0.012), m["team"], scale=(0.8, 1.2, 1.0), parent=b)  # its knot
        for z in (0.86, 0.91, 0.96):  # the waistcoat's buttons
            sphere(0.0065, on_front(R, 0.0, z, 0.005), m["brass"], subdiv=1, parent=b)
        sphere(0.009, on_front(R, 0.0, 0.81, 0.006), m["facing"], subdiv=1, parent=b)  # the coat's button
        # A watch chain from a buttonhole to the pocket.
        chain = MeshBuilder("watch_chain")
        chain.tube([on_front(R, 0.002, 0.91, 0.007), on_front(R, 0.02, 0.888, 0.007), on_front(R, 0.042, 0.882, 0.007), on_front(R, 0.058, 0.895, 0.006)], 0.0032, m["gold"], sides=5)
        chain.finish(parent=b)
        # A white wing collar, and a team square in the breast pocket.
        cylinder(0.043, 0.036, (0, 0, 1.12), m["shirt"], verts=16, radius_top=0.046, parent=b)
        for s in (-1, 1):
            box((0.012, 0.02, 0.016), (0.044, 0.017 * s, 1.104), m["shirt"], rot=(0.5 * s, 0.4, 0), parent=b)  # the wings
        px, py, _ = on_front(R, 0.09, 1.0, 0.003)
        a = math.atan2(py, px)
        box((0.008, 0.044, 0.01), (px, py, 0.995), m["facing"], rot=(0, -0.04, a), parent=b, bevel=False)
        box((0.01, 0.03, 0.024), (px - 0.002, py, 1.01), m["team"], rot=(0, -0.04, a), parent=b)

    def _hat(self, m):
        m = self.m
        b, h = self.body, self.HEAD
        # A walrus moustache and mutton chops.
        for side in (-1, 1):
            tash = sphere(0.026, (0.08, 0.021 * side, h - 0.034), m["whiskers"], scale=(0.62, 1.3, 0.55), parent=b)
            tash.rotation_euler = (0.38 * side, 0, 0)
            sphere(0.028, (0.018, 0.074 * side, h - 0.036), m["whiskers"], scale=(0.9, 0.45, 1.5), parent=b)
        # The bowler: a round crown, a team band, a narrow brim curled up at
        # the sides.
        felt, cx, z0 = m["felt"], -0.008, h + 0.036
        _dome("bowler_crown", felt, b, cx, z0, 0.1, 0.118, stretch=1.1, power=2.6)
        band = cylinder(0.1005, 0.026, (cx, 0, z0 + 0.014), m["team"], verts=28, parent=b)
        band.scale = (1.1, 1.0, 1.0)
        _brim(
            "bowler_brim",
            felt,
            b,
            cx,
            z0 + 0.002,
            0.096,
            lambda a: 0.136 + 0.012 * math.cos(a) ** 2,
            lambda a: 0.006 - 0.024 * math.sin(a) ** 2,
            thickness=0.009,
        )

    def _arms(self, m):
        sleeved_arms(self, self.coat, m["skin"], self.m["shirt"])

    def _legs(self, m):
        # Charcoal trousers to the ankle over black boots.
        d = self.m
        self.legs, self.knees = [], []
        for side in (-1, 1):
            p = empty(f"hip{side}", (0, 0.062 * side, self.HIP_Z), parent=self.root)
            k = empty(f"knee{side}", (0, 0, -self.KNEE), parent=p)
            cylinder(0.05, 0.31, (0, 0, -0.155), d["trousers"], verts=12, radius_top=0.057, parent=p)  # thigh
            sphere(0.048, (0, 0, 0), d["trousers"], parent=k)  # knee
            cylinder(0.042, 0.28, (0, 0, -0.14), d["trousers"], verts=12, radius_top=0.047, parent=k)
            cylinder(0.04, 0.06, (0, 0, -0.29), d["boots"], verts=12, parent=k)  # the boot's ankle
            box((0.125, 0.058, 0.05), (0.03, 0, -0.316), d["boots"], parent=k)
            sphere(0.031, (0.085, 0, -0.319), d["boots"], scale=(1.15, 1.0, 0.72), parent=k)  # toe
            box((0.15, 0.064, 0.012), (0.036, 0, -0.343), d["sole"], parent=k)
            box((0.034, 0.058, 0.02), (-0.02, 0, -0.338), d["sole"], parent=k)  # heel
            self.legs.append(p)
            self.knees.append(k)


# The camp ----------------------------------------------------------------------


def _camp_mats():
    m = industrial.mats()
    m.update({k: v for k, v in mats().items() if k not in m})
    m.update(
        {
            "galv": paint("indmerch_galvanised", (0.62, 0.64, 0.64), (0.46, 0.4, 0.34), scale=7, roughness=0.42, metallic=0.5),
            "trim": paint("indmerch_trim", (0.9, 0.86, 0.74), (0.76, 0.71, 0.58), scale=8),
            "interior": paint("indmerch_interior", (0.12, 0.09, 0.07), (0.07, 0.05, 0.04), scale=6),
            "shelf": paint("indmerch_shelf", (0.42, 0.29, 0.17), (0.28, 0.18, 0.1), scale=10),
            "enamel": paint("indmerch_enamel", (0.13, 0.25, 0.52), (0.08, 0.16, 0.36), scale=5, roughness=0.3),
            "enamel_edge": paint("indmerch_enamel_edge", (0.95, 0.94, 0.9), (0.84, 0.83, 0.79), scale=5, roughness=0.3),
            "truck_red": paint("indmerch_truck_red", (0.5, 0.13, 0.1), (0.34, 0.07, 0.05), scale=6, roughness=0.5),
            "apple": paint("indmerch_apple", (0.7, 0.12, 0.08), (0.5, 0.06, 0.04), scale=6, roughness=0.4),
            "green_apple": paint("indmerch_green_apple", (0.52, 0.66, 0.2), (0.36, 0.48, 0.12), scale=6, roughness=0.4),
            "jar": paint("indmerch_jar", (0.7, 0.78, 0.76), (0.56, 0.64, 0.62), scale=4, roughness=0.1),
            "sweets_red": paint("indmerch_sweets_red", (0.9, 0.28, 0.32), (0.7, 0.16, 0.2), scale=30, roughness=0.3),
            "sweets_yellow": paint("indmerch_sweets_yellow", (0.98, 0.82, 0.3), (0.8, 0.6, 0.16), scale=30, roughness=0.3),
            "sweets_green": paint("indmerch_sweets_green", (0.4, 0.72, 0.4), (0.24, 0.52, 0.26), scale=30, roughness=0.3),
            "tin_red": paint("indmerch_tin_red", (0.66, 0.16, 0.12), (0.46, 0.09, 0.07), scale=5, roughness=0.35, metallic=0.4),
            "tin_blue": paint("indmerch_tin_blue", (0.18, 0.3, 0.52), (0.11, 0.18, 0.34), scale=5, roughness=0.35, metallic=0.4),
            "tin_green": paint("indmerch_tin_green", (0.2, 0.4, 0.26), (0.12, 0.26, 0.16), scale=5, roughness=0.35, metallic=0.4),
            "bottle": paint("indmerch_bottle", (0.22, 0.32, 0.18), (0.12, 0.2, 0.1), scale=4, roughness=0.15),
            "bottle_brown": paint("indmerch_bottle_brown", (0.38, 0.2, 0.08), (0.24, 0.11, 0.04), scale=4, roughness=0.15),
            "label": paint("indmerch_label", (0.92, 0.88, 0.76), (0.78, 0.74, 0.6), scale=6),
            "bolt_blue": paint("indmerch_bolt_blue", (0.22, 0.28, 0.48), (0.14, 0.18, 0.32), scale=10),
            "bolt_cream": paint("indmerch_bolt_cream", (0.9, 0.85, 0.72), (0.74, 0.68, 0.54), scale=10),
            "bolt_red": paint("indmerch_bolt_red", (0.58, 0.16, 0.14), (0.4, 0.09, 0.08), scale=10),
        }
    )
    return m


# The kiosk's walls: x from its front (facing -X) to its back, y from its
# side (facing -Y) to its back; the eaves' heights at the front and back.
KX0, KX1, KY0, KY1 = -0.12, 0.36, -0.26, 0.38
EAVE_FRONT, EAVE_BACK = 0.64, 0.79
WALL = 0.035
# The serving hatch in the front wall.
HY0, HY1, HZ0, HZ1 = -0.17, 0.27, 0.3, 0.48
# The display window in the side wall.
WINDOW = (KX0 + 0.08, KX0 + 0.26, 0.28, 0.49)


def _eave(x):
    return EAVE_FRONT + (x - KX0) / (KX1 - KX0) * (EAVE_BACK - EAVE_FRONT)


def _boarding(mb, mat, axis, plane, a0, a1, z0, z1, out, pitch=0.05):
    """Vertical boards on a wall face: battens standing `out` off the plane
    `plane` (x = plane for axis 'x', y = plane for 'y'), from a0 to a1
    along the wall, z0 to z1 (each a function of where it stands)."""
    n = max(1, int((a1 - a0) / pitch))
    for k in range(n + 1):
        a = a0 + (a1 - a0) * k / n
        lo, hi = z0(a), z1(a)
        if hi - lo < 0.02:
            continue
        if axis == "x":
            mb.box((plane + out, a, (lo + hi) / 2), (0.008, 0.012, hi - lo), mat)
        else:
            mb.box((a, plane + out, (lo + hi) / 2), (0.012, 0.008, hi - lo), mat)


def _side_wall(mb, mat, y0, y1, x0, x1, top, foot=lambda x: 0.0):
    """A wall along X from x0 to x1, y0..y1 thick, from `foot(x)` up to
    `top(x)` (the roof's slope)."""
    lo = [(x0, y0, foot(x0)), (x1, y0, foot(x1)), (x1, y1, foot(x1)), (x0, y1, foot(x0))]
    hi = [(x0, y0, top(x0)), (x1, y0, top(x1)), (x1, y1, top(x1)), (x0, y1, top(x0))]
    mb.hexa(lo + hi, mat)


def _corrugated_roof(m, x_lo, x_hi, y0, y1, z_lo, z_hi):
    """A lean-to roof of corrugated iron from its low edge (x_lo, z_lo) up
    to its high one (x_hi, z_hi), y0..y1 across: a sheet with ribs running
    down the slope, a lapped seam across it, and rust round the nails."""
    mb = MeshBuilder("corrugated_roof")
    t = 0.012
    lo = [(x_lo, y0, z_lo), (x_hi, y0, z_hi), (x_hi, y1, z_hi), (x_lo, y1, z_lo)]
    mb.hexa(lo + [(x, y, z + t) for x, y, z in lo], m["galv"])
    n = int((y1 - y0) / 0.026)
    for k in range(n + 1):
        y = y0 + 0.008 + (y1 - y0 - 0.016) * k / n
        mb.tube([(x_lo - 0.002, y, z_lo + t), (x_hi + 0.002, y, z_hi + t)], 0.0058, m["galv"], sides=6)
    xm = (x_lo + x_hi) / 2
    zm = (z_lo + z_hi) / 2 + t + 0.004
    mb.box((xm, (y0 + y1) / 2, zm), (0.014, y1 - y0, 0.006), tint(m["galv"], 0.82), rot=(0, -math.atan2(z_hi - z_lo, x_hi - x_lo), 0))
    return mb.finish()


def _sweet_jar(m, x, y, z, sweets):
    """A glass sweet jar with a tin lid, full of sweets."""
    cylinder(0.026, 0.052, (x, y, z + 0.026), m[sweets], verts=12)
    cylinder(0.029, 0.062, (x, y, z + 0.031), m["jar"], verts=14)
    cylinder(0.02, 0.012, (x, y, z + 0.068), m["tin"], verts=12)
    sphere(0.008, (x, y, z + 0.077), m["tin"], subdiv=1)


def _sack_truck(m, x, y, rot=0.0):
    """A sack truck standing on its toe plate: two iron wheels, a frame of
    red iron with wooden handles, a crate on its toe."""
    root = _root(x, y, 0.0, rot)
    lean = 0.14  # the frame leans back toward -X, over its wheels

    def up(px, py, pz):
        return (px - pz * math.sin(lean), py, pz * math.cos(lean))

    mb = MeshBuilder("sack_truck")
    for s in (-1, 1):
        mb.tube([up(0.0, s * 0.07, 0.01), up(0.0, s * 0.066, 0.4), up(-0.03, s * 0.062, 0.45)], 0.008, m["truck_red"], sides=6)
    for z in (0.14, 0.28):
        mb.tube([up(0.0, -0.07, z), up(0.0, 0.07, z)], 0.006, m["truck_red"], sides=5)
    mb.box((0.05, 0, 0.006), (0.1, 0.15, 0.012), m["iron"])  # toe plate
    mb.finish(parent=root)
    hx, _, hz = up(-0.04, 0, 0.455)
    cylinder(0.011, 0.15, (hx, 0, hz), m["timber"], verts=8, rot=(math.pi / 2, 0, 0), parent=root)  # handle bar
    for s in (-1, 1):
        cylinder(0.05, 0.022, (-0.045, s * 0.095, 0.05), m["iron"], verts=16, rot=(math.pi / 2, 0, 0), parent=root)
        cylinder(0.018, 0.026, (-0.045, s * 0.095, 0.05), m["truck_red"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)
    cylinder(0.007, 0.2, (-0.045, 0, 0.05), m["iron"], verts=6, rot=(math.pi / 2, 0, 0), parent=root)  # axle
    crate = _crate(m, 0.075, 0, s=0.13, rot=0.0, z=0.012)
    crate.parent = root
    return root


def _apple_crate(m, x, y, rot=0.0, z=0.0, seed=0, fruit="apple"):
    """A crate heaped with apples."""
    _crate(m, x, y, s=0.15, rot=rot, z=z)
    rng = random.Random(seed)
    mb = MeshBuilder("apples")
    for i in range(14):
        ax = x + rng.uniform(-0.05, 0.05)
        ay = y + rng.uniform(-0.05, 0.05)
        az = z + 0.15 + 0.012 + 0.02 * (1 - (abs(ax - x) + abs(ay - y)) / 0.1)
        mat = m[fruit] if rng.random() > 0.15 else m["green_apple"]
        mb.box((ax, ay, az), (0.026, 0.026, 0.024), mat)
    obj = mb.finish()
    bev = obj.modifiers.new("round", "BEVEL")
    bev.width, bev.segments = 0.011, 3
    return obj


def camp():
    """The pedlar's booth (see the module's docstring), about a tile across:
    the kiosk at the back (+X, +Y), its hatch toward -X and its window
    toward -Y, the two faces the game's camera sees."""
    m = _camp_mats()
    team, trim = m["team"], m["trim"]
    walls = MeshBuilder("kiosk")
    # The front wall round the hatch, the side walls up to the roof's
    # slope, the back wall.
    fx = KX0 + WALL / 2
    for (y0, y1, z0, z1) in ((KY0, KY1, 0.0, HZ0), (KY0, KY1, HZ1, EAVE_FRONT), (KY0, HY0, HZ0, HZ1), (HY1, KY1, HZ0, HZ1)):
        walls.box((fx, (y0 + y1) / 2, (z0 + z1) / 2), (WALL, y1 - y0, z1 - z0), team)
    wx0, wx1, wz0, wz1 = WINDOW
    for x0, x1, foot, top in ((KX0, wx0, None, _eave), (wx1, KX1, None, _eave), (wx0, wx1, None, lambda x: wz0), (wx0, wx1, lambda x: wz1, _eave)):
        _side_wall(walls, team, KY0, KY0 + WALL, x0, x1, top, foot or (lambda x: 0.0))
    _side_wall(walls, team, KY1 - WALL, KY1, KX0, KX1, _eave)
    walls.box((KX1 - WALL / 2, (KY0 + KY1) / 2, EAVE_BACK / 2), (WALL, KY1 - KY0, EAVE_BACK), team)
    # Boarding on the two faces that show.
    _boarding(walls, team, "x", KX0, KY0 + 0.03, KY1 - 0.03, lambda a: 0.06, lambda a: HZ0 if HY0 - 0.01 < a < HY1 + 0.01 else EAVE_FRONT - 0.08, -0.004)
    _boarding(walls, team, "y", KY0, KX0 + 0.03, KX1 - 0.03, lambda a: 0.06, lambda a: wz0 - 0.03 if wx0 - 0.012 < a < wx1 + 0.012 else _eave(a) - 0.04, -0.004)
    walls.finish()
    # Inside: dark, and a rack of goods standing just behind the hatch (the
    # camera looks down through it, so anything further in stays unseen).
    box((KX1 - KX0 - 2 * WALL, KY1 - KY0 - 2 * WALL, 0.01), ((KX0 + KX1) / 2, (KY0 + KY1) / 2, HZ0 - 0.02), m["interior"], bevel=False)
    box((0.01, HY1 - HY0 + 0.06, HZ1 - HZ0 + 0.04), (KX0 + 0.13, (HY0 + HY1) / 2, (HZ0 + HZ1) / 2), m["interior"], bevel=False)
    goods = MeshBuilder("shelf_goods")
    rng = random.Random(7)
    kinds = ("tin_red", "tin_blue", "tin_green", "bottle", "bottle_brown", "label", "bolt_blue", "tin_red", "bolt_red")
    rx = KX0 + 0.075
    for z in (HZ0 - 0.005, HZ0 + 0.085):
        goods.box((rx, (HY0 + HY1) / 2, z), (0.07, HY1 - HY0 + 0.02, 0.01), m["shelf"])
        y = HY0 + 0.004
        while y < HY1 - 0.03:
            w = rng.uniform(0.022, 0.034)
            h = rng.uniform(0.045, 0.075)
            goods.box((rx + rng.uniform(-0.01, 0.01), y + w / 2, z + 0.005 + h / 2), (0.04, w, h), m[rng.choice(kinds)])
            y += w + rng.uniform(0.004, 0.01)
    goods.finish()
    # Cream trim: corner posts, a frame round the hatch, a dark plinth.
    for x, y in ((KX0, KY0), (KX0, KY1), (KX1, KY0)):
        h = _eave(x)
        box((0.034, 0.034, h), (x, y, h / 2), trim)
    for y in (HY0, HY1):
        box((0.02, 0.024, HZ1 - HZ0 + 0.02), (KX0 - 0.004, y, (HZ0 + HZ1) / 2), trim)
    box((0.03, KY1 - KY0 + 0.02, 0.03), (KX0 - 0.006, (KY0 + KY1) / 2, 0.015), m["timber"])  # the plinth
    box((KX1 - KX0 + 0.02, 0.03, 0.03), ((KX0 + KX1) / 2, KY0 - 0.006, 0.015), m["timber"])
    # The signboard: a team board in a cream frame across the front, between
    # the hatch and the eave, painted with cream lettering.
    sy0, sy1, sz0, sz1 = KY0 + 0.03, KY1 - 0.03, HZ1 + 0.035, EAVE_FRONT - 0.025
    box((0.022, sy1 - sy0 + 0.03, sz1 - sz0 + 0.026), (KX0 - 0.012, (sy0 + sy1) / 2, (sz0 + sz1) / 2), trim)
    box((0.016, sy1 - sy0, sz1 - sz0), (KX0 - 0.026, (sy0 + sy1) / 2, (sz0 + sz1) / 2), team, bevel=False)
    letters = MeshBuilder("lettering")
    y = sy0 + 0.04
    rng = random.Random(3)
    while y < sy1 - 0.04:
        w = rng.choice((0.016, 0.02, 0.024))
        letters.box((KX0 - 0.035, y + w / 2, (sz0 + sz1) / 2), (0.004, w, (sz1 - sz0) * 0.5), trim)
        y += w + (0.028 if rng.random() < 0.2 else 0.01)
    letters.finish()
    # The shutter, hinged under the signboard and propped up on two rods
    # from the counter's brackets; the counter let down below the hatch.
    sx, sz, angle = KX0 - 0.014, HZ1 + 0.012, math.radians(14)
    depth = 0.19
    shutter = _root(sx, (HY0 + HY1) / 2, sz, 0.0)
    shutter.rotation_euler = (0, angle, 0)
    box((depth, HY1 - HY0 + 0.04, 0.016), (-depth / 2, 0, 0.0), team, parent=shutter)
    box((depth + 0.012, HY1 - HY0 + 0.052, 0.008), (-depth / 2, 0, -0.011), trim, parent=shutter, bevel=False)
    tip_x, tip_z = sx - depth * math.cos(angle), sz + depth * math.sin(angle) - 0.012
    cx0, ctop = KX0 - 0.15, HZ0
    box((KX0 - cx0, HY1 - HY0, 0.02), ((cx0 + KX0) / 2, (HY0 + HY1) / 2, ctop - 0.01), m["shelf"])
    rods = MeshBuilder("props")
    for y in (HY0 + 0.03, HY1 - 0.03):
        rods.tube([(KX0 - 0.005, y, ctop - 0.16), (cx0 + 0.02, y, ctop - 0.02)], 0.006, m["cast_iron"], sides=5)  # bracket
        rods.tube([(cx0 + 0.02, y, ctop), (tip_x + 0.01, y, tip_z - 0.004)], 0.004, m["cast_iron"], sides=5)  # prop
    rods.finish()
    # On the counter: brass scales, sweet jars and a stack of tins.
    _scales(m, cx0 + 0.075, HY0 + 0.09, ctop)
    for k, (y, sweets) in enumerate(((0.05, "sweets_red"), (0.11, "sweets_yellow"), (0.17, "sweets_green"))):
        _sweet_jar(m, cx0 + 0.07 + 0.012 * (k % 2), y, ctop, sweets)
    for k, mat in enumerate(("tin_red", "tin_blue", "tin_red")):
        cylinder(0.021, 0.032, (cx0 + 0.075, HY1 - 0.035, ctop + 0.016 + k * 0.033), m[mat], verts=12)
    # The display window on the side, goods on its sill behind the glass,
    # and an enamel sign beside it.
    box((wx1 - wx0, 0.004, wz1 - wz0), ((wx0 + wx1) / 2, KY0 + WALL * 0.4, (wz0 + wz1) / 2), clear("indmerch_window_glass"), bevel=False)
    for x in (wx0, (wx0 + wx1) / 2, wx1):
        box((0.016, 0.02, wz1 - wz0 + 0.02), (x, KY0 - 0.004, (wz0 + wz1) / 2), trim)
    box((wx1 - wx0 + 0.03, 0.03, 0.018), ((wx0 + wx1) / 2, KY0 - 0.006, wz0 - 0.004), trim)  # sill
    box((wx1 - wx0 + 0.02, 0.02, 0.018), ((wx0 + wx1) / 2, KY0 - 0.004, wz1 + 0.006), trim)
    box((wx1 - wx0, 0.01, wz1 - wz0), ((wx0 + wx1) / 2, KY0 + WALL + 0.07, (wz0 + wz1) / 2), m["interior"], bevel=False)
    for k, mat in enumerate(("bolt_red", "tin_blue", "sweets_yellow", "bolt_blue", "tin_green")):
        h = 0.04 + 0.018 * (k % 2)
        box((0.026, 0.03, h), (wx0 + 0.024 + k * 0.034, KY0 + WALL + 0.02, wz0 + h / 2 + 0.002), m[mat])
    ex, ez = KX0 + 0.36, 0.36
    box((0.1, 0.01, 0.13), (ex, KY0 - 0.01, ez), m["enamel_edge"], bevel=False)
    box((0.086, 0.012, 0.116), (ex, KY0 - 0.012, ez), m["enamel"], bevel=False)
    box((0.06, 0.013, 0.014), (ex, KY0 - 0.013, ez + 0.02), m["enamel_edge"], bevel=False)
    box((0.044, 0.013, 0.01), (ex, KY0 - 0.013, ez - 0.012), m["enamel_edge"], bevel=False)
    # The roof, and a stovepipe through it at the back.
    _corrugated_roof(m, KX0 - 0.08, KX1 + 0.05, KY0 - 0.06, KY1 + 0.05, _eave(KX0 - 0.08) - 0.004, _eave(KX1 + 0.05) + 0.002)
    px, py = KX1 - 0.1, KY1 - 0.1
    cylinder(0.022, 0.15, (px, py, _eave(px) + 0.07), m["cast_iron"], verts=12)
    cylinder(0.05, 0.03, (px, py, _eave(px) + 0.16), m["cast_iron"], verts=12, radius_top=0.008)  # its hat
    ring(0.024, 0.005, (px, py, _eave(px) + 0.02), m["cast_iron"], segments=12)
    # Before the hatch: crates of apples, a barrel and sacks.
    _apple_crate(m, KX0 - 0.3, KY1 - 0.04, rot=0.15, seed=1)
    _apple_crate(m, KX0 - 0.31, KY1 - 0.21, rot=-0.1, seed=2, fruit="green_apple")
    _barrel(m, KX0 - 0.1, KY1 + 0.1, r=0.07, h=0.2)
    m["burlap"] = paint("indmerch_burlap", (0.6, 0.48, 0.32), (0.44, 0.34, 0.21), scale=18)
    _sack(m, KX0 - 0.44, KY1 - 0.42, rot=0.4, r=0.07, mat="burlap")
    _sack(m, KX0 - 0.37, KY1 - 0.52, rot=1.2, r=0.06, mat="burlap")
    # On the side: the sack truck with a crate, and his trunk and team
    # bundle as they came off his back.
    _sack_truck(m, KX0 + 0.04, KY0 - 0.27, rot=math.radians(205))
    t = _root(KX1 - 0.1, KY0 - 0.22, 0.0, 0.25)
    _trunk(m, m["tan"], -0.13, 0.13, -0.09, 0.09, 0.0, 0.16, t, handle=True)
    _bundle((0.22, 0.17, 0.12), (0.0, 0.0, 0.22), m["oilcloth"], parent=t, soft=0.035)
    mb = MeshBuilder("bundle_rope")
    for at in (0.3, 0.7):
        _lashing(m, mb, -0.11, 0.11, -0.085, 0.085, 0.16, 0.28, "x", at)
    mb.finish(parent=t)
    # A gas lamp at the front corner.
    industrial.gas_lamp(m, KX0 - 0.26, KY0 - 0.22, h=0.62)


UNITS = {"merchant": Pedlar}
LOOKS = {"merchant_camp": camp}
PORTRAIT_LOOKS = {}
