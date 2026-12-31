"""The Industrial era's engines of war (tier 3 of the catapult, trebuchet and
warship lines, about 1850-1910): one look for every culture, in the team
colour. See industrial.py and render_all.py, "Eras".

- `FieldGun` (the catapult's line): a light field gun on a two-wheeled
  carriage, team-painted, with a shield. No crew, no horses: it rolls by
  itself, like the plain engines.
- `SiegeCannon` (the trebuchet's line): a heavy siege howitzer on a big
  girder carriage, its wheels shod with plates, the barrel raised high.
- `Ironclad` (the warship's line): a steam turret ship with a dark iron
  hull, a team band and funnel band, two turrets, a raked funnel smoking,
  a pole mast with a team pennant, and the team ensign at the stern.

The guns have the plain engines' animations: `idle` (at rest, loaded),
`walk` (carriage lifted by the trail and rolling on the axle) and `attack`,
one loop a shot: the first frame fires, a bright flash at the muzzle and
the smoke starting; the barrel recoils along its cradle and the carriage
kicks while the smoke drifts and thins; and the barrel has run out to rest
by the last frame, which the game holds until the next shot. The game
draws the shell in flight, so there is none here. The ironclad has the
plain warship's `idle` and `sail`, floating on the water line (Z = 0)
with a holdout disc hiding what dips below.

Materials are named `indeng_*` (`kit.paint` keeps one material per name).
"""

import math
import random

import bpy
from mathutils import Matrix, Vector

from kit import MeshBuilder, box, cylinder, empty, lumpy, paint, ring, sphere, tint
from models import BM, Hull, Streamer, rod, stretch, water_cut
from running_gear import scuff
from siege import _Engine, _keyframes, _smooth


# Materials ---------------------------------------------------------------------


def _glow(name, colour, strength):
    """A flat emission: the flash of a shot."""
    mat = bpy.data.materials.get(name)
    if mat is not None:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    nodes.clear()
    out = nodes.new("ShaderNodeOutputMaterial")
    emit = nodes.new("ShaderNodeEmission")
    emit.inputs["Color"].default_value = (*colour, 1.0)
    emit.inputs["Strength"].default_value = strength
    mat.node_tree.links.new(emit.outputs["Emission"], out.inputs["Surface"])
    mat["team"] = 0
    return mat


def _halo(name, colour, strength):
    """A soft glow: emission fading out toward the rim of its ball."""
    mat = bpy.data.materials.get(name)
    if mat is not None:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    if hasattr(mat, "surface_render_method"):
        mat.surface_render_method = "BLENDED"
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    nodes.clear()
    out = nodes.new("ShaderNodeOutputMaterial")
    emit = nodes.new("ShaderNodeEmission")
    emit.inputs["Color"].default_value = (*colour, 1.0)
    emit.inputs["Strength"].default_value = strength
    clear = nodes.new("ShaderNodeBsdfTransparent")
    mix = nodes.new("ShaderNodeMixShader")
    facing = nodes.new("ShaderNodeLayerWeight")
    facing.inputs["Blend"].default_value = 0.5
    fall = nodes.new("ShaderNodeMapRange")
    fall.interpolation_type = "SMOOTHSTEP"
    fall.inputs["From Min"].default_value = 0.05
    fall.inputs["From Max"].default_value = 0.55
    fall.inputs["To Min"].default_value = 0.85
    fall.inputs["To Max"].default_value = 0.0
    links.new(facing.outputs["Facing"], fall.inputs["Value"])
    links.new(fall.outputs["Result"], mix.inputs["Fac"])
    links.new(clear.outputs[0], mix.inputs[1])
    links.new(emit.outputs[0], mix.inputs[2])
    links.new(mix.outputs[0], out.inputs["Surface"])
    mat["team"] = 0
    return mat


def _haze(name, base, shade):
    """Smoke: a soft, lit puff whose opacity is its object colour's alpha
    (so each puff can fade on its own), thinning toward its rim and in
    wisps."""
    mat = bpy.data.materials.get(name)
    if mat is not None:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    for attr, value in (("surface_render_method", "BLENDED"), ("use_transparent_shadow", True)):
        if hasattr(mat, attr):
            try:
                setattr(mat, attr, value)
            except (TypeError, ValueError):
                pass
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 1.0
    coord = nodes.new("ShaderNodeTexCoord")
    noise = nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 2.4
    noise.inputs["Detail"].default_value = 3.0
    links.new(coord.outputs["Object"], noise.inputs["Vector"])
    ramp = nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position = 0.3
    ramp.color_ramp.elements[0].color = (*shade, 1.0)
    ramp.color_ramp.elements[1].position = 0.72
    ramp.color_ramp.elements[1].color = (*base, 1.0)
    links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
    links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])

    facing = nodes.new("ShaderNodeLayerWeight")
    facing.inputs["Blend"].default_value = 0.5
    rim = nodes.new("ShaderNodeMapRange")
    rim.interpolation_type = "SMOOTHSTEP"
    rim.inputs["From Min"].default_value = 0.3
    rim.inputs["From Max"].default_value = 0.92
    rim.inputs["To Min"].default_value = 1.0
    rim.inputs["To Max"].default_value = 0.0
    links.new(facing.outputs["Facing"], rim.inputs["Value"])
    wisp = nodes.new("ShaderNodeMapRange")
    wisp.inputs["From Min"].default_value = 0.3
    wisp.inputs["From Max"].default_value = 0.65
    wisp.inputs["To Min"].default_value = 0.0
    wisp.inputs["To Max"].default_value = 0.14
    links.new(noise.outputs["Fac"], wisp.inputs["Value"])
    info = nodes.new("ShaderNodeObjectInfo")
    a = nodes.new("ShaderNodeMath")
    a.operation = "MULTIPLY"
    links.new(rim.outputs["Result"], a.inputs[0])
    links.new(wisp.outputs["Result"], a.inputs[1])
    b = nodes.new("ShaderNodeMath")
    b.operation = "MULTIPLY"
    links.new(a.outputs[0], b.inputs[0])
    links.new(info.outputs["Alpha"], b.inputs[1])
    links.new(b.outputs[0], bsdf.inputs["Alpha"])
    mat["team"] = 0
    return mat


def _froth(name, colour):
    """Foam on the water: a disc whose opacity (its object colour's alpha)
    falls off toward its rim and breaks up into blotches."""
    mat = bpy.data.materials.get(name)
    if mat is not None:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    if hasattr(mat, "surface_render_method"):
        mat.surface_render_method = "BLENDED"
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*colour, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.55
    coord = nodes.new("ShaderNodeTexCoord")
    flat = nodes.new("ShaderNodeVectorMath")
    flat.operation = "MULTIPLY"
    flat.inputs[1].default_value = (1.0, 1.0, 0.0)
    links.new(coord.outputs["Object"], flat.inputs[0])
    dist = nodes.new("ShaderNodeVectorMath")
    dist.operation = "LENGTH"
    links.new(flat.outputs["Vector"], dist.inputs[0])
    rim = nodes.new("ShaderNodeMapRange")
    rim.interpolation_type = "SMOOTHSTEP"
    rim.inputs["From Min"].default_value = 0.25
    rim.inputs["From Max"].default_value = 1.0
    rim.inputs["To Min"].default_value = 1.0
    rim.inputs["To Max"].default_value = 0.0
    links.new(dist.outputs["Value"], rim.inputs["Value"])
    noise = nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 4.0
    noise.inputs["Detail"].default_value = 6.0
    links.new(coord.outputs["Object"], noise.inputs["Vector"])
    blotch = nodes.new("ShaderNodeMapRange")
    blotch.inputs["From Min"].default_value = 0.4
    blotch.inputs["From Max"].default_value = 0.62
    blotch.inputs["To Min"].default_value = 0.0
    blotch.inputs["To Max"].default_value = 0.19
    links.new(noise.outputs["Fac"], blotch.inputs["Value"])
    info = nodes.new("ShaderNodeObjectInfo")
    a = nodes.new("ShaderNodeMath")
    a.operation = "MULTIPLY"
    links.new(rim.outputs["Result"], a.inputs[0])
    links.new(blotch.outputs["Result"], a.inputs[1])
    b = nodes.new("ShaderNodeMath")
    b.operation = "MULTIPLY"
    links.new(a.outputs[0], b.inputs[0])
    links.new(info.outputs["Alpha"], b.inputs[1])
    links.new(b.outputs[0], bsdf.inputs["Alpha"])
    mat["team"] = 0
    return mat


def _mats():
    """The buildings' palette plus the engines' own materials."""
    m = BM()
    m.update(
        {
            "paint": paint("indeng_team_paint", (0, 0, 0), team=True, roughness=0.7),
            "steel": paint("indeng_gun_steel", (0.2, 0.21, 0.23), (0.1, 0.11, 0.12), scale=8, roughness=0.42, metallic=0.55),
            "bright": paint("indeng_bright_steel", (0.62, 0.63, 0.64), (0.42, 0.43, 0.45), scale=8, roughness=0.3, metallic=0.85),
            "black": paint("indeng_blacked_iron", (0.11, 0.11, 0.12), (0.05, 0.05, 0.06), scale=8, roughness=0.5, metallic=0.4),
            "brass": paint("indeng_brass", (0.86, 0.66, 0.3), (0.6, 0.42, 0.16), scale=8, roughness=0.3, metallic=0.75),
            "spokes": paint("indeng_wheel_oak", (0.56, 0.4, 0.25), (0.38, 0.25, 0.14), scale=10),
            "bore": paint("indeng_bore", (0.03, 0.03, 0.03), (0.01, 0.01, 0.01), roughness=0.6),
            "hull": paint("indeng_hull_iron", (0.12, 0.125, 0.135), (0.06, 0.065, 0.07), scale=6, roughness=0.6, metallic=0.15),
            "armour": paint("indeng_armour", (0.22, 0.23, 0.25), (0.12, 0.13, 0.14), scale=7, roughness=0.5, metallic=0.4),
            "deck": paint("indeng_deck", (0.42, 0.34, 0.25), (0.3, 0.23, 0.16), scale=14),
            "white": paint("indeng_white_paint", (0.88, 0.87, 0.82), (0.72, 0.71, 0.66), scale=6, roughness=0.6),
            "buff": paint("indeng_buff", (0.78, 0.63, 0.4), (0.6, 0.46, 0.26), scale=6, roughness=0.6),
            "foam": paint("indeng_foam", (0.93, 0.96, 0.98), (0.76, 0.85, 0.9), scale=9, roughness=0.6),
            "froth": _froth("indeng_froth", (0.95, 0.97, 0.98)),
            "smoke": _haze("indeng_powder_smoke", (0.9, 0.89, 0.86), (0.62, 0.62, 0.62)),
            "coal_smoke": _haze("indeng_coal_smoke", (0.34, 0.33, 0.32), (0.17, 0.17, 0.17)),
            "flash": _glow("indeng_flash", (1.0, 0.42, 0.04), 2.2),
            "halo": _halo("indeng_flash_halo", (1.0, 0.36, 0.03), 1.3),
            "flash_core": _glow("indeng_flash_core", (1.0, 0.92, 0.7), 20.0),
        }
    )
    return m


def _show(objs, shown):
    for o in objs:
        o.hide_render = not shown


def _quiet(obj):
    """Light that casts no shadow (a flash, smoke)."""
    obj.visible_shadow = False
    return obj


def _toward(d):
    """Euler angles turning +Z toward the direction `d`."""
    return Vector(d).normalized().to_track_quat("Z", "Y").to_euler()


# Wheels ------------------------------------------------------------------------


def _hoop(mb, r_in, r_out, width, mat, segments=36):
    """A flat band round the Y axis (a felloe or a tyre)."""
    rings = []
    for k in range(segments + 1):
        a = 2 * math.pi * k / segments
        s, c = math.sin(a), math.cos(a)
        rings.append([(r * s, y, r * c) for r, y in ((r_in, -width / 2), (r_out, -width / 2), (r_out, width / 2), (r_in, width / 2))])
    mb.loft(rings, mat, smooth=True, cap=False)


def _gun_wheel(m, parent, at, r, width, spokes=12, shoes=0, side=1):
    """An artillery wheel turning about Y: an oak felloe in an iron tyre,
    `spokes` spokes into a hooped nave and an axle cap; `shoes` iron plates
    linked round the tyre (the girdle of a heavy gun's wheel)."""
    hub = empty("wheel", at, parent=parent)
    mb = MeshBuilder("gun_wheel")
    _hoop(mb, r - 0.055 * r / 0.3, r - 0.014, width, m["spokes"])
    _hoop(mb, r - 0.016, r, width * 1.08, m["black"])
    nave = 0.055 * r / 0.3
    length = r - 0.05 * r / 0.3 - nave
    for k in range(spokes):
        a = 2 * math.pi * k / spokes
        mid = nave + length / 2
        mb.box((math.sin(a) * mid, 0.0, math.cos(a) * mid), (0.026 * r / 0.3, 0.02 * r / 0.3, length + 0.02), m["spokes"], rot=(0, a, 0))
    for k in range(shoes):
        a = 2 * math.pi * (k + 0.5) / shoes
        rr = r + 0.014
        mb.box((math.sin(a) * rr, 0.0, math.cos(a) * rr), (2 * math.pi * r / shoes * 0.8, width * 2.1, 0.026), m["black"], rot=(0, a, 0))
        # The links between the plates.
        b = 2 * math.pi * k / shoes
        mb.box((math.sin(b) * (rr - 0.004), 0.0, math.cos(b) * (rr - 0.004)), (0.04, width * 1.1, 0.02), m["iron"], rot=(0, b, 0))
    mb.finish(parent=hub)
    cylinder(nave, width * 1.7, (0, 0, 0), m["spokes"], verts=14, rot=(math.pi / 2, 0, 0), parent=hub)
    for y in (-width * 0.85, width * 0.85):
        ring(nave, nave * 0.14, (0, y, 0), m["black"], rot=(math.pi / 2, 0, 0), parent=hub, segments=16)
    cylinder(nave * 0.55, width * 0.9, (0, side * width * 1.2, 0), m["black"], verts=10, rot=(math.pi / 2, 0, 0), parent=hub)
    return hub


def _plate(mb, profile, y0, y1, mat):
    """A plate with the outline `profile` ((x, z) corners, four of them)
    standing between y0 and y1."""
    mb.hexa([(x, y0, z) for x, z in profile] + [(x, y1, z) for x, z in profile], mat)


# Smoke -------------------------------------------------------------------------


class _Smoke:
    """A cloud of lumpy puffs that can each move, grow and fade."""

    def __init__(self, parent, mat, count, seed, lumps=0.28, flat=False):
        rng = random.Random(seed)
        self.puffs = []
        for i in range(count):
            if flat:
                # A patch of foam lying on the water.
                p = cylinder(1.0, 0.004, (0, 0, 0), mat, verts=24, parent=parent, smooth=False)
                p.rotation_euler = (0, 0, rng.uniform(-0.3, 0.3))
            else:
                p = sphere(1.0, (0, 0, 0), mat, subdiv=3, parent=parent)
                lumpy(p, strength=lumps, size=0.55, seed=seed * 17 + i)
                p.modifiers["lump"].texture_coords = "LOCAL"
                p.rotation_euler = (rng.uniform(0, 6.3), rng.uniform(0, 6.3), rng.uniform(0, 6.3))
            _quiet(p)
            self.puffs.append(p)
        self.rng = rng

    def put(self, i, at, radius, alpha, shape=(1.0, 1.0, 0.9)):
        p = self.puffs[i]
        shown = alpha > 0.03 and radius > 0.004
        p.hide_render = not shown
        p.location = at
        p.scale = tuple(radius * k for k in shape)
        p.color = (1.0, 1.0, 1.0, max(0.0, min(1.0, alpha)))

    def clear(self):
        _show(self.puffs, False)


class _ShotSmoke(_Smoke):
    """The smoke of one shot: a jet blown out along the bore, billows
    rolling out to the sides, and some hanging at the muzzle; it slows,
    swells, rises and thins away."""

    def __init__(self, parent, mat, at, axis, size, count=14, seed=3):
        super().__init__(parent, mat, count, seed)
        rng = self.rng
        self.at, self.size = Vector(at), size
        axis = self.axis = Vector(axis).normalized()
        side = axis.cross(Vector((0, 0, 1))).normalized()
        lift = side.cross(axis).normalized()
        self.plan = []
        jet = int(count * 0.55)
        for i in range(count):
            if i < jet:
                # Along the bore, the further out the bigger.
                k = i / max(jet - 1, 1)
                d = axis + side * rng.uniform(-0.12, 0.12) + lift * rng.uniform(0.0, 0.18)
                reach, r1, follow = 0.08 + 0.62 * k, 0.09 + 0.09 * k, max(0.0, 1.0 - 2.5 * k)
            elif i < count - 1:
                # Rolling out to the sides at the muzzle.
                sgn = 1 if i % 2 else -1
                d = axis * rng.uniform(0.2, 0.5) + side * sgn + lift * rng.uniform(0.1, 0.4)
                reach, r1, follow = rng.uniform(0.12, 0.24), rng.uniform(0.08, 0.11), 0.4
            else:
                d = axis * 0.2 + lift
                reach, r1, follow = 0.06, 0.08, 1.0
            self.plan.append((d.normalized(), reach * size, r1 * size, follow, rng.uniform(0.62, 0.78), rng.uniform(0.8, 0.95)))

    def shot(self, t, back=0.0):
        """`t` into the attack loop (0 the shot), the barrel `back` from
        its rest (the smoke nearest the muzzle trails after it); None
        clears it."""
        if t is None:
            self.clear()
            return
        age = t + 0.035
        for i, (d, reach, r1, follow, life, a0) in enumerate(self.plan):
            out = 1.0 - math.exp(-age / 0.09)
            grow = 1.0 - math.exp(-age / 0.15)
            at = self.at + d * reach * out - self.axis * back * follow + Vector((0.0, 0.0, 0.3 * self.size * age**1.3))
            radius = r1 * (0.25 + 0.75 * grow) * (1.0 + 0.7 * age)
            fade = max(0.0, 1.0 - age / life)
            # Thin on the first frame, so the flash shows through.
            self.put(i, at, radius, a0 * fade**1.3 * (0.35 + 0.65 * _smooth(age / 0.15)))


def _flash(m, parent, at, axis, size):
    """The muzzle flash: a white-hot core, a tongue of fire along the bore
    and short jets out to the sides. Returns its parts."""
    holder = empty("flash", at, parent=parent)
    holder.rotation_euler = _toward(axis)
    parts = [
        sphere(0.12 * size, (0, 0, 0.09 * size), m["halo"], scale=(1.0, 1.0, 1.4), subdiv=3, parent=holder),
        sphere(0.055 * size, (0, 0, 0.02 * size), m["flash_core"], subdiv=2, parent=holder),
        cylinder(0.085 * size, 0.34 * size, (0, 0, 0.17 * size), m["flash"], verts=14, radius_top=0.004, parent=holder),
        cylinder(0.062 * size, 0.27 * size, (0, 0, 0.15 * size), m["flash_core"], verts=12, radius_top=0.003, parent=holder),
    ]
    for k in range(6):
        phi = 2 * math.pi * (k + 0.25) / 6
        d = Vector((math.sin(1.0) * math.cos(phi), math.sin(1.0) * math.sin(phi), math.cos(1.0)))
        ln = (0.13 if k % 2 else 0.1) * size
        parts.append(cylinder(0.03 * size, ln, tuple(d * (ln / 2 + 0.02 * size)), m["flash"], verts=8, radius_top=0.002, rot=_toward(d), parent=holder))
    for p in parts:
        _quiet(p)
    return parts


def _tilt_about(obj, angle, pivot):
    """Turn `obj` by `angle` about Y through `pivot` (in its parent's
    coordinates)."""
    p = Vector(pivot)
    obj.rotation_euler = (0, angle, 0)
    obj.location = p - Matrix.Rotation(angle, 3, "Y") @ p


# Guns --------------------------------------------------------------------------


class _Gun(_Engine):
    """What the guns share: a cradle at the trunnions raised `ELEV`, the
    barrel sliding back along it (`gun`), the flash and smoke of a shot, and
    the carriage kicking up about its spade. `SIZE` scales the whole gun,
    smoke and all, from the measurements it is built to."""

    SPOKES = 12
    SECTORS = 3  # four spokes per cycle, ten degrees per sample
    SPOKED = True
    SIZE = 1.0
    ELEV = 0.0
    TRUNNION = (0.0, 0.0, 0.45)
    MUZZLE = 0.7  # from the trunnions along the bore
    RECOIL = 0.2
    SPADE = (-0.9, 0.0, 0.0)
    KICK = 0.035
    BLAST = 1.0

    def __init__(self, name):
        super().__init__(name)
        self.m = _mats()
        # The plated Siege Cannon rides on the shoes outside its rim.
        self.roll_distance = math.tau / self.SECTORS * self.AXLE[2] * self.SIZE
        self.size = empty("size", parent=self.root)
        self.size.scale = (self.SIZE,) * 3
        self.body.parent = self.size
        self.cradle = empty("cradle", self.TRUNNION, parent=self.body)
        self.cradle.rotation_euler = (0, -self.ELEV, 0)
        self.gun = empty("gun", parent=self.cradle)

    def _roll(self, t):
        # Lift the trail off the road. The axle stays at contact height
        # and the wheels counter the pitch inherited from the carriage.
        pitch = .056 + .009 * math.sin(math.tau * t)
        _tilt_about(self.body, pitch, self.AXLE)
        for wheel in self.wheels:
            wheel.rotation_euler.y = math.tau / self.SECTORS * t - pitch

    def _axis(self):
        return Vector((math.cos(self.ELEV), 0.0, math.sin(self.ELEV)))

    def _muzzle(self):
        return Vector(self.TRUNNION) + self._axis() * self.MUZZLE

    def _blast_parts(self, seed):
        self.road_marks = [
            scuff(w, math.copysign(self.FACE, w.location.y), self.WHEEL, self.SECTORS, spoked=self.SPOKED)
            for w in self.wheels
        ]
        self.flash = _flash(self.m, self.body, self._muzzle() + self._axis() * 0.01, self._axis(), self.BLAST)
        self.smoke = _ShotSmoke(self.size, self.m["smoke"], self._muzzle(), self._axis(), self.BLAST, seed=seed)

    def pose(self, anim, t):
        self.gun.location = (0, 0, 0)
        self.cradle.rotation_euler.y = -self.ELEV
        _show(self.flash, False)
        self.smoke.shot(None)
        if anim == "walk":
            self._roll(t)
            return
        self._still()
        if anim == "idle":
            # Check elevation at the trunnions, then ease back to the
            # firing angle. Keep the carriage and spade planted.
            phase = math.tau * t
            self.cradle.rotation_euler.y -= .016 * (1 - math.cos(phase + .18*(1 - math.cos(phase))))
        if anim != "attack":
            return
        # The barrel is already going back as it fires, is right back the
        # next frame, and runs out again on the recoil buffer.
        back = _keyframes([(0., .18), (.0625, 1.), (.15, .96), (.73, 0.)], t)
        self.gun.location = (-self.RECOIL * back, 0, 0)
        kick = _keyframes([(0., .08), (.12, 1.), (.29, 0.), (.38, .14), (.55, 0.)], t)
        _tilt_about(self.body, -self.KICK * kick, self.SPADE)
        _show(self.flash, t < 0.06)
        self.smoke.shot(t, self.RECOIL * back)


class FieldGun(_Gun):
    """A light breech-loading field gun: a steel barrel on a recoil cradle
    between the cheeks of a team-painted box trail, a team-painted shield,
    two oak wheels in iron tyres with axle-tree boxes between them, and a
    spade, eye and handspike at the end of the trail."""

    SIZE = 1.15
    AXLE = (0.12, 0.0, 0.3)
    WHEEL = 0.3
    FACE = .026
    TRACK = 0.35
    TRUNNION = (0.14, 0.0, 0.45)
    MUZZLE = 0.72
    RECOIL = 0.2
    SPADE = (-0.9, 0.0, 0.0)
    KICK = 0.04
    BLAST = 1.25

    def __init__(self):
        super().__init__("field_gun")
        m, b = self.m, self.body
        ax, _, az = self.AXLE
        for side in (-1, 1):
            self.wheels.append(_gun_wheel(m, b, (ax, side * self.TRACK, az), self.WHEEL, 0.05, self.SPOKES, side=side))
        cylinder(0.022, 2 * self.TRACK + 0.04, self.AXLE, m["black"], verts=10, rot=(math.pi / 2, 0, 0), parent=b)
        box((0.085, 0.58, 0.07), (ax, 0, az), m["paint"], parent=b)  # axle tree

        mb = MeshBuilder("carriage")
        # The box trail, tapering back to the spade.
        x0, z0, x1, z1 = ax + 0.08, az + 0.01, self.SPADE[0] + 0.03, 0.065
        rings = []
        for k in range(7):
            s = k / 6
            x, zc = x0 + (x1 - x0) * s, z0 + (z1 - z0) * s
            w, h = 0.2 - 0.08 * s, 0.09 - 0.025 * s
            rings.append([(x, -w / 2, zc - h / 2), (x, w / 2, zc - h / 2), (x, w / 2, zc + h / 2), (x, -w / 2, zc + h / 2)])
        mb.loft(rings, m["paint"])
        # Cheeks over the axle carrying the trunnions.
        tx, _, tz = self.TRUNNION
        for side in (-1, 1):
            y0 = side * 0.075
            _plate(mb, [(-0.2, 0.3), (tx + 0.13, 0.28), (tx + 0.1, tz + 0.04), (tx - 0.12, tz + 0.04)], y0, y0 + side * 0.024, m["paint"])
            mb.box((tx - 0.03, side * 0.1, tz + 0.045), (0.3, 0.02, 0.014), m["black"])  # strap along the top
        # Axle-tree boxes either side of the cheeks.
        for side in (-1, 1):
            mb.box((ax - 0.02, side * 0.2, az + 0.09), (0.16, 0.15, 0.11), m["wood"])
            mb.box((ax - 0.02, side * 0.2, az + 0.148), (0.17, 0.16, 0.014), m["paint"])
            for dx in (-0.06, 0.04):
                mb.box((ax - 0.02 + dx, side * 0.2, az + 0.09), (0.012, 0.155, 0.115), m["black"])
        # The trail's end: spade, eye and a handspike.
        sx = self.SPADE[0]
        mb.box((sx + 0.01, 0, 0.05), (0.03, 0.17, 0.11), m["black"], rot=(0, 0.35, 0))
        mb.box((sx + 0.12, 0, z1 + 0.04), (0.16, 0.11, 0.012), m["black"])
        mb.tube([(sx + 0.45, 0.075, z1 + 0.09), (sx + 0.05, 0.075, z1 + 0.03)], 0.011, m["black"])  # handspike, stowed
        for x in (sx + 0.1, sx + 0.38):
            mb.box((x, 0.068, z1 + 0.06), (0.025, 0.03, 0.03), m["black"])
        # A tool box on the trail.
        mb.box((-0.42, 0, 0.23), (0.17, 0.11, 0.06), m["wood"])
        mb.box((-0.42, 0, 0.262), (0.18, 0.12, 0.01), m["black"])
        mb.finish(parent=b)
        ring(0.03, 0.009, (sx - 0.005, 0, z1 + 0.03), m["black"], rot=(0, math.pi / 2 - 0.3, 0), parent=b)

        # The shield: two side plates and a top across, a slot for the
        # barrel, an apron below the axle, its top edge rolled.
        shield = empty("shield", (ax + 0.15, 0, 0), parent=b)
        shield.rotation_euler = (0, -0.1, 0)
        sb = MeshBuilder("shield")
        for side in (-1, 1):
            sb.box((0, side * 0.185, 0.45), (0.016, 0.25, 0.36), m["paint"])
        sb.box((0, 0, 0.58), (0.016, 0.12, 0.1), m["paint"])
        sb.box((0.0, 0, 0.21), (0.016, 0.5, 0.14), m["paint"])  # apron
        sb.tube([(0.0, -0.31, 0.635), (0.0, 0.31, 0.635)], 0.011, m["black"], sides=8)
        for side in (-1, 1):
            sb.tube([(0.0, side * 0.31, 0.27), (0.0, side * 0.31, 0.635)], 0.009, m["black"], sides=6)
            sb.box((0.0, side * 0.27, 0.28), (0.02, 0.06, 0.025), m["black"])  # hinge
        sb.finish(parent=shield)

        # The cradle: a recoil buffer under the barrel, trunnions, the
        # elevating screw and its handwheel.
        c = self.cradle
        cylinder(0.034, 0.62, (0.12, 0, -0.052), m["steel"], verts=14, rot=(0, math.pi / 2, 0), parent=c)
        cylinder(0.038, 0.05, (0.44, 0, -0.052), m["black"], verts=14, rot=(0, math.pi / 2, 0), parent=c)
        box((0.5, 0.05, 0.02), (0.06, 0, -0.025), m["bright"], parent=c)  # the slide
        cylinder(0.026, 0.2, (0, 0, 0), m["black"], verts=10, rot=(math.pi / 2, 0, 0), parent=c)
        cylinder(0.012, 0.09, (tx - 0.2, 0, 0.33), m["black"], verts=8, parent=b)  # elevating screw
        hw = (-0.1 + tx, 0.13, tz - 0.08)
        ring(0.045, 0.007, hw, m["black"], rot=(math.pi / 2, 0, 0), parent=b, segments=16)
        box((0.09, 0.006, 0.008), hw, m["black"], parent=b)
        cylinder(0.008, 0.06, (hw[0], 0.1, hw[2]), m["black"], verts=6, rot=(math.pi / 2, 0, 0), parent=b)

        # The barrel, along +X from the trunnions: breech ring, jacket,
        # chase and muzzle, a breech block with its lever and a sight.
        g = self.gun
        steel = m["steel"]
        cylinder(0.054, 0.22, (-0.19, 0, 0), steel, verts=18, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.048, 0.34, (0.09, 0, 0), steel, verts=18, radius_top=0.039, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.035, 0.42, (0.47, 0, 0), steel, verts=16, radius_top=0.029, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.034, 0.045, (self.MUZZLE - 0.02, 0, 0), steel, verts=16, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.016, 0.01, (self.MUZZLE + 0.001, 0, 0), m["bore"], verts=12, rot=(0, math.pi / 2, 0), parent=g)
        for x in (-0.08, 0.26):
            ring(0.05 if x < 0 else 0.04, 0.007, (x, 0, 0), steel, rot=(0, math.pi / 2, 0), parent=g, segments=18)
        cylinder(0.047, 0.03, (-0.315, 0, 0), m["bright"], verts=18, rot=(0, math.pi / 2, 0), parent=g)
        lever = rod(0.008, m["black"], parent=g)
        stretch(lever, (-0.33, 0.0, 0.0), (-0.36, -0.07, -0.05))
        sphere(0.014, (-0.36, -0.07, -0.05), m["black"], subdiv=1, parent=g)
        box((0.08, 0.018, 0.03), (-0.12, 0.06, 0.03), m["brass"], parent=g)
        box((0.012, 0.012, 0.04), (-0.15, 0.06, 0.06), m["brass"], parent=g)
        self._blast_parts(seed=5)
        self.pose("idle", 0.0)


class SiegeCannon(_Gun):
    """A heavy siege howitzer: a big steel barrel raised high in a cradle
    with recoil cylinders and a toothed elevating arc, between the
    team-painted girders of a long carriage with a cross transom, a shell
    tray and a spade; two big wheels shod with linked plates."""

    AXLE = (0.2, 0.0, 0.48)
    WHEEL = 0.45
    FACE = .036
    TRACK = 0.52
    ELEV = math.radians(30)
    TRUNNION = (0.24, 0.0, 0.7)
    MUZZLE = 1.05
    RECOIL = 0.3
    SPADE = (-1.5, 0.0, 0.0)
    KICK = 0.03
    BLAST = 1.55

    def __init__(self):
        super().__init__("siege_cannon")
        m, b = self.m, self.body
        ax, _, az = self.AXLE
        for side in (-1, 1):
            self.wheels.append(_gun_wheel(m, b, (ax, side * self.TRACK, az), self.WHEEL, 0.07, self.SPOKES, shoes=12, side=side))
        cylinder(0.035, 2 * self.TRACK + 0.06, self.AXLE, m["black"], verts=12, rot=(math.pi / 2, 0, 0), parent=b)

        mb = MeshBuilder("carriage")
        tx, _, tz = self.TRUNNION
        sx = self.SPADE[0]
        for side in (-1, 1):
            y0, y1 = side * 0.17, side * 0.215
            # The bracket over the axle carrying the trunnions, and the
            # girder running back to the spade.
            _plate(mb, [(ax - 0.42, az - 0.08), (ax + 0.2, az - 0.08), (tx + 0.12, tz + 0.06), (tx - 0.2, tz + 0.06)], y0, y1, m["paint"])
            _plate(mb, [(ax - 0.45, az - 0.08), (ax - 0.42, az + 0.12), (sx + 0.06, 0.2), (sx + 0.06, 0.06)], y0, y1, m["paint"])
            # Flanges along the girder's top and bottom.
            mb.tube([(ax - 0.42, side * 0.193, az + 0.13), (sx + 0.06, side * 0.193, 0.21)], 0.016, m["black"], sides=6)
            mb.tube([(ax + 0.18, side * 0.193, az - 0.09), (sx + 0.06, side * 0.193, 0.05)], 0.016, m["black"], sides=6)
            mb.box((tx, side * 0.235, tz), (0.16, 0.03, 0.12), m["black"])  # trunnion cap
        # Transoms between the girders, the spade and the plate over it.
        mb.box((ax - 0.05, 0, az - 0.04), (0.12, 0.38, 0.1), m["paint"])
        mb.box((-0.98, 0, 0.17), (0.1, 0.36, 0.08), m["paint"])
        mb.box((sx + 0.07, 0, 0.13), (0.1, 0.44, 0.14), m["paint"])
        mb.box((sx + 0.0, 0, 0.07), (0.035, 0.5, 0.16), m["black"], rot=(0, 0.4, 0))
        mb.box((sx + 0.12, 0, 0.21), (0.2, 0.46, 0.014), m["black"])
        for side in (-1, 1):  # handles to swing the trail by
            mb.tube([(sx + 0.16, side * 0.21, 0.17), (sx + 0.16, side * 0.3, 0.19), (sx + 0.1, side * 0.36, 0.2)], 0.014, m["black"])
        # A tray of shells between the girders behind the breech.
        mb.box((-1.22, 0, 0.16), (0.3, 0.3, 0.025), m["wood"])
        for y in (-0.07, 0.07):
            mb.tube([(-1.35, y, 0.22), (-1.12, y, 0.22)], 0.055, m["brass"], sides=12)
            mb.tube([(-1.12, y, 0.22), (-1.06, y, 0.22), (-1.02, y, 0.22)], 0.055, m["steel"], sides=12, radius_end=0.012)
        mb.finish(parent=b)
        # Handwheels on the brackets: a big one to raise the barrel on the
        # left, a small one to traverse it on the right.
        for side, r in ((1, 0.09), (-1, 0.06)):
            hw = (ax - 0.18, side * 0.26, az + 0.12)
            ring(r, 0.01, hw, m["black"], rot=(math.pi / 2, 0, 0), parent=b, segments=18)
            for k in range(3):
                box((2 * r, 0.008, 0.012), hw, m["black"], rot=(0, k * math.pi / 3, 0), parent=b)
            sphere(0.02, hw, m["brass"], subdiv=1, parent=b)

        # The cradle: two recoil cylinders under the barrel and one over it,
        # trunnions, and the toothed arc it is raised by.
        c = self.cradle
        for y in (-0.075, 0.075):
            cylinder(0.05, 0.9, (0.18, y, -0.15), m["steel"], verts=14, rot=(0, math.pi / 2, 0), parent=c)
            cylinder(0.056, 0.06, (0.62, y, -0.15), m["black"], verts=14, rot=(0, math.pi / 2, 0), parent=c)
        cylinder(0.038, 0.78, (0.12, 0, 0.15), m["steel"], verts=12, rot=(0, math.pi / 2, 0), parent=c)
        box((0.8, 0.26, 0.05), (0.16, 0, -0.1), m["steel"], parent=c)
        box((0.7, 0.07, 0.03), (0.12, 0, -0.07), m["bright"], parent=c)  # the slide
        cylinder(0.05, 0.42, (0, 0, 0), m["black"], verts=12, rot=(math.pi / 2, 0, 0), parent=c)
        arc = MeshBuilder("arc")
        for side in (-1, 1):
            pts = [(0.34 * math.cos(a), side * 0.15, 0.34 * math.sin(a)) for a in (math.radians(d) for d in range(190, 262, 8))]
            arc.tube(pts, 0.016, m["brass"], sides=6)
        arc.finish(parent=c)

        # The barrel: breech ring, a jacket hooped at the trunnions, the
        # chase and a muzzle band; the breech screw with its handle.
        g = self.gun
        steel = m["steel"]
        cylinder(0.13, 0.34, (-0.42, 0, 0), steel, verts=22, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.12, 0.56, (0.03, 0, 0), steel, verts=22, radius_top=0.1, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.09, 0.72, (0.66, 0, 0), steel, verts=20, radius_top=0.078, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.088, 0.07, (self.MUZZLE - 0.035, 0, 0), steel, verts=20, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.05, 0.012, (self.MUZZLE + 0.001, 0, 0), m["bore"], verts=14, rot=(0, math.pi / 2, 0), parent=g)
        for x, r in ((-0.25, 0.125), (0.0, 0.12), (0.3, 0.104)):
            ring(r, 0.012, (x, 0, 0), steel, rot=(0, math.pi / 2, 0), parent=g, segments=22)
        cylinder(0.115, 0.04, (-0.61, 0, 0), m["bright"], verts=22, rot=(0, math.pi / 2, 0), parent=g)
        handle = rod(0.012, m["black"], parent=g)
        stretch(handle, (-0.63, 0, 0), (-0.66, 0.0, -0.15))
        sphere(0.022, (-0.66, 0.0, -0.15), m["black"], subdiv=1, parent=g)
        box((0.12, 0.03, 0.05), (-0.2, 0.13, 0.08), m["brass"], parent=g)  # the sight
        self._blast_parts(seed=11)
        self.pose("idle", 0.0)


# The ironclad ------------------------------------------------------------------


class _IronHull:
    """A decked iron hull, bow toward +X, built as levels from below the
    water line (s < 0) up to the deck edge (s = 1): a ram bow reaching
    furthest forward at the water, a round counter stern overhanging it,
    a little tumblehome and a sheer rising to the bow."""

    def __init__(self, length, beam, freeboard, ram=0.1, counter=0.07, sheer=(0.015, 0.06), n=34):
        self.L, self.B, self.F = length, beam, freeboard
        self.ram, self.counter, self.sheer = ram, counter, sheer
        self.us = [(1 - math.cos(math.pi * i / n)) / 2 for i in range(n + 1)]

    def x(self, u, s):
        stern = -self.L / 2 + self.counter * (1 - s)
        bow = self.L / 2 - self.ram * s
        return stern + (bow - stern) * u

    def half(self, u, s):
        a = 2 * u - 1
        f = max(0.0, 1 - a**1.9) ** 0.8 if a >= 0 else max(0.0, 1 - (-a) ** 3.0) ** 0.42
        return self.B / 2 * f * (1 - 0.06 * max(s, 0.0) ** 2)

    def deck(self, u):
        a = 2 * u - 1
        return self.F + (self.sheer[1] if a > 0 else self.sheer[0]) * abs(a) ** 2.5

    def at(self, u, s, side=1, out=0.0):
        return (self.x(u, s), side * (self.half(u, s) + out), s * self.deck(u))

    def u_of(self, x):
        """The station fraction at deck level for x."""
        return min(1.0, max(0.0, (x + self.L / 2) / (self.L - self.ram)))

    def deck_z(self, x):
        return self.deck(self.u_of(x))

    def deck_half(self, x):
        return self.half(self.u_of(x), 1.0)

    def ring(self, s, out=0.0):
        port = [self.at(u, s, 1, out) for u in self.us]
        star = [self.at(u, s, -1, out) for u in reversed(self.us[1:-1])]
        return port + star

    def band(self, mb, mat, s0, s1, u0, u1, out=0.004, inset=0.003):
        """A strip on both sides between levels s0 and s1, stations u0..u1."""
        us = [u for u in self.us if u0 <= u <= u1]
        for side in (1, -1):
            rings = []
            for u in us:
                top, bot = self.at(u, s1, side, out), self.at(u, s0, side, out)
                top_in, bot_in = self.at(u, s1, side, -inset), self.at(u, s0, side, -inset)
                rings.append([top, bot, bot_in, top_in])
            mb.loft(rings, mat)


class _Wake:
    """Foam of a ship under way, as soft flat patches on the water flowing
    aft and thinning: the white water at the stem, the bow wave peeling
    back along both sides, and the screw's wash behind the stern."""

    ROW = 6

    def __init__(self, hull, mat, parent):
        self.hull = hull
        self.foam = _Smoke(parent, mat, 2 + 4 * self.ROW, seed=31, flat=True)

    def pose(self, t):
        hull, foam, n = self.hull, self.foam, self.ROW
        x_bow, x_stern = hull.x(1.0, 0.0), hull.x(0.0, 0.0)
        z = 0.004
        foam.put(0, (x_bow + 0.0, 0.0, z), 0.1, 1.0, (1.6, 1.0, 1.0))
        foam.put(1, (x_stern - 0.05, 0.0, z), 0.14, 1.0, (1.5, 1.0, 1.0))
        i = 2
        for k in range(n):
            q = (k + t) / n
            fade = _smooth(q / 0.12) * (1.0 - q) ** 1.2
            # The bow wave: out along both sides, spreading as it goes.
            x = x_bow - 0.06 - 0.9 * q
            u = min(1.0, max(0.0, (x - x_stern) / (x_bow - x_stern)))
            for sgn in (1, -1):
                y = sgn * (hull.half(u, 0.0) + 0.02 + 0.24 * q)
                foam.put(i, (x, y, z), 0.07 + 0.06 * q, fade, (2.0, 0.8, 1.0))
                i += 1
            # The wash: churned up under the stern, a broad path behind.
            x = x_stern - 0.1 - 0.55 * q
            for sgn in (1, -1):
                y = sgn * (0.045 + 0.05 * q)
                foam.put(i, (x, y, z), 0.1 + 0.07 * q, fade, (1.7, 1.0, 1.0))
                i += 1

    def clear(self):
        self.foam.clear()


class _Flag:
    """A flag flying aft (-X) from its hoist: a chain of hinged strips,
    waved by `pose`."""

    def __init__(self, mat, parent, at, width, height, segments=5):
        self.hinges = []
        seg = width / segments
        p, loc = parent, at
        for k in range(segments):
            h = empty("flag", loc, parent=p)
            box((seg + 0.004, 0.008, height), (-seg / 2, 0, -height / 2), mat, parent=h, bevel=False)
            self.hinges.append(h)
            p, loc = h, (-seg, 0, 0)

    def pose(self, t, amp, droop):
        for k, h in enumerate(self.hinges):
            h.rotation_euler = (0, droop if k == 0 else droop * 0.15, amp * math.sin(2 * math.pi * t - 1.2 * k) * (0.45 + 0.2 * k))


class Ironclad:
    """A steam turret ship about 2.5 tiles long: a dark iron hull with a ram
    bow and a team band, a turret fore and aft with two guns each, an
    armoured breastwork amidships under a white hurricane deck carrying a
    raked buff funnel (team band, black top, smoking), a wheelhouse and
    bridge, two boats and ventilators; a pole mast with a fighting top,
    signal yard and team pennant; a team ensign at the stern and a jack at
    the bow. Bow toward +X, on the water line Z = 0. Animations: idle and
    sail (steaming: bow wave and wake, smoke streaming aft)."""

    FUNNEL = (-0.02, 0.0)
    FUNNEL_TOP = 1.0
    RAKE = 0.08

    def __init__(self):
        m = self.m = _mats()
        self.root = empty("ironclad")
        f = self.float = empty("float", parent=self.root)
        hull = self.hull = _IronHull(2.5, 0.62, 0.15)

        # The hull: plating, a wooden deck, the team band and a black
        # sheer strake.
        mb = MeshBuilder("iron_hull")
        mb.loft([hull.ring(s) for s in (-0.4, 0.0, 0.2, 0.4, 0.6, 0.8, 0.92, 1.0)], m["hull"], smooth=True, cap=False)
        rings = []
        for u in hull.us:
            x, h, z = hull.x(u, 1.0), hull.half(u, 1.0), hull.deck(u)
            rings.append([(x, -h, z - 0.02), (x, h, z - 0.02), (x, h, z + 0.003), (x, -h, z + 0.003)])
        mb.loft(rings, m["deck"])
        hull.band(mb, m["paint"], 0.5, 0.78, 0.05, 0.97)
        hull.band(mb, m["black"], 0.9, 1.0, 0.0, 1.0, out=0.003)
        # Seams down the deck.
        seam = tint(m["deck"], 0.6)
        for k in range(-4, 5):
            y = k * 0.06
            xs = [hull.x(u, 1.0) for u in hull.us if hull.half(u, 1.0) > abs(y) + 0.02]
            if len(xs) > 1:
                mb.box(((xs[0] + xs[-1]) / 2, y, hull.deck(0.5) + 0.004), (xs[-1] - xs[0], 0.004, 0.002), seam)
        mb.finish(parent=f)
        water_cut(parent=self.root)

        # Foam round the water line, and (under way) the bow wave and wake.
        fb = MeshBuilder("foam")
        for side in (1, -1):
            rings = []
            for u in hull.us:
                x, h = hull.x(u, 0.0), hull.half(u, 0.0)
                w = 0.022 + 0.04 * max(0.0, 2 * u - 1) ** 2
                rings.append([(x, side * (h - 0.01), 0.0), (x, side * (h + w), 0.0), (x, side * (h + w), 0.006), (x, side * (h - 0.01), 0.008)])
            fb.loft(rings, m["foam"])
        fb.finish(parent=self.root)
        self.wake = _Wake(hull, m["froth"], self.root)

        # The breastwork amidships and the hurricane deck on it.
        z0 = hull.deck(0.5)
        box((0.7, 0.44, 0.11), (-0.04, 0, z0 + 0.055), m["armour"], parent=f)
        for x in (-0.3, -0.04, 0.22):
            box((0.012, 0.445, 0.11), (x, 0, z0 + 0.055), m["black"], parent=f, bevel=False)
        zh = z0 + 0.11
        box((0.8, 0.5, 0.016), (-0.04, 0, zh + 0.008), m["deck"], parent=f)
        self.zh = zh = zh + 0.016
        for side in (1, -1):
            box((0.8, 0.012, 0.03), (-0.04, side * 0.25, zh + 0.012), m["white"], parent=f)

        # Turrets fore and aft, each with two guns.
        for x, facing in ((0.66, 1), (-0.7, -1)):
            zd = hull.deck_z(x)
            t = empty("turret", (x, 0, zd), parent=f)
            t.rotation_euler = (0, 0, 0 if facing > 0 else math.pi)
            cylinder(0.17, 0.14, (0, 0, 0.07), m["armour"], verts=28, radius_top=0.165, parent=t)
            for z in (0.035, 0.09):
                ring(0.169, 0.005, (0, 0, z), m["black"], parent=t, segments=28)
            cylinder(0.168, 0.016, (0, 0, 0.148), m["black"], verts=28, radius_top=0.15, parent=t)
            box((0.09, 0.08, 0.04), (-0.04, 0, 0.17), m["armour"], parent=t)  # sighting hood
            box((0.01, 0.06, 0.012), (0.006, 0, 0.18), m["bore"], parent=t)
            for y in (-0.055, 0.055):
                box((0.02, 0.06, 0.06), (0.16, y, 0.075), m["bore"], parent=t)
                cylinder(0.026, 0.3, (0.3, y, 0.075), m["steel"], verts=12, radius_top=0.021, rot=(0, math.pi / 2, 0), parent=t)
                cylinder(0.025, 0.03, (0.44, y, 0.075), m["steel"], verts=12, rot=(0, math.pi / 2, 0), parent=t)
                cylinder(0.011, 0.006, (0.456, y, 0.075), m["bore"], verts=10, rot=(0, math.pi / 2, 0), parent=t)

        # The funnel, raked aft: buff with a team band and a black top.
        fx, fy = self.FUNNEL
        fun = empty("funnel", (fx, fy, zh), parent=f)
        fun.rotation_euler = (0, -self.RAKE, 0)
        h = self.FUNNEL_TOP - zh
        for r, z0_, z1_, mat in ((0.088, 0.0, h * 0.72, m["buff"]), (0.092, h * 0.6, h * 0.72, m["paint"]), (0.091, h * 0.72, h, m["black"]), (0.1, 0.0, 0.05, m["armour"])):
            o = cylinder(r, z1_ - z0_, (0, 0, (z0_ + z1_) / 2), mat, verts=24, parent=fun)
            o.scale = (1.18, 0.92, 1.0)
        o = cylinder(0.08, 0.01, (0, 0, h - 0.004), m["bore"], verts=20, parent=fun)
        o.scale = (1.18, 0.92, 1.0)
        ring(0.093, 0.008, (0, 0, h), m["black"], parent=fun, segments=24).scale = (1.18, 0.92, 1.0)
        cylinder(0.012, h + 0.06, (-0.115, 0, (h + 0.06) / 2), m["buff"], verts=8, parent=fun)  # steam pipe
        self.funnel = fun

        # Wheelhouse and bridge ahead of the mast.
        wx = 0.25
        box((0.13, 0.2, 0.09), (wx, 0, zh + 0.045), m["white"], parent=f)
        box((0.006, 0.17, 0.03), (wx + 0.066, 0, zh + 0.06), m["glass"], parent=f, bevel=False)
        for side in (1, -1):
            box((0.09, 0.006, 0.03), (wx, side * 0.101, zh + 0.06), m["glass"], parent=f, bevel=False)
        box((0.17, 0.56, 0.014), (wx, 0, zh + 0.097), m["deck"], parent=f)  # bridge across the beam
        for side in (1, -1):
            box((0.16, 0.008, 0.035), (wx, side * 0.28, zh + 0.12), m["white"], parent=f)
            box((0.03, 0.03, 0.02), (wx + 0.04, side * 0.265, zh + 0.115), m["lacquer" if side > 0 else "copper"], parent=f)

        # Two boats on chocks either side abaft the funnel, ventilators.
        bm = {
            "hull": [m["white"], tint(m["white"], 0.95), tint(m["white"], 1.04)],
            "tar": m["white"],
            "inner": m["wood"],
            "deck": m["wood"],
            "foam": m["foam"],
        }
        for side in (1, -1):
            holder = empty("boat", (-0.25, side * 0.165, zh + 0.025), parent=f)
            Hull(0.27, 0.085, 0.045, rise=(0.012, 0.018), rake=(0.75, 0.7), deck=(0.06, 0.06), floor=0.008, wall=0.006, n=14).build(
                m, bm, parent=holder, strakes=2, ribs=(), tar=False, foam=False, stem=False, name="ship_boat"
            )
            for x in (-0.33, -0.17):
                box((0.02, 0.07, 0.03), (x, side * 0.165, zh + 0.012), m["wood"], parent=f)
            # A cowl ventilator.
            vx, vy = 0.06, side * 0.17
            cylinder(0.018, 0.1, (vx, vy, zh + 0.05), m["white"], verts=10, parent=f)
            cowl = empty("cowl", (vx, vy, zh + 0.11), parent=f)
            cowl.rotation_euler = (0, 0, math.pi if side > 0 else 0.0)
            cylinder(0.03, 0.05, (0.012, 0, 0.0), m["white"], verts=12, radius_top=0.036, rot=(0, math.pi / 2 - 0.5, 0), parent=cowl)
            cylinder(0.028, 0.01, (0.03, 0, 0.012), m["bore"], verts=12, rot=(0, math.pi / 2 - 0.5, 0), parent=cowl)

        # The mast: a pole with a fighting top, signal yard, topmast and
        # pennant, shrouds to the hurricane deck, a stay to the bow.
        mx = 0.12
        top = 1.86
        cylinder(0.024, 1.16 - zh, (mx, 0, (1.16 + zh) / 2), m["white"], verts=12, radius_top=0.02, parent=f)
        cylinder(0.014, top - 1.1, (mx, 0, (top + 1.1) / 2), m["timber"], verts=10, radius_top=0.01, parent=f)
        cylinder(0.075, 0.05, (mx, 0, 1.12), m["armour"], verts=20, parent=f)
        ring(0.075, 0.009, (mx, 0, 1.15), m["black"], parent=f, segments=20)
        cylinder(0.009, 0.5, (mx, 0, 1.5), m["timber"], verts=8, rot=(math.pi / 2, 0, 0), parent=f)
        sphere(0.018, (mx, 0, top + 0.01), m["timber"], subdiv=1, parent=f)
        self.pennant = Streamer(m["paint"], f, (mx, 0, top - 0.02), length=0.42, height=0.07, segments=5)
        for side in (1, -1):
            for x in (mx - 0.1, mx + 0.06):
                stretch(rod(0.004, m["rope"], parent=f), (mx, side * 0.02, 1.1), (x, side * 0.25, zh))
            stretch(rod(0.003, m["rope"], parent=f), (mx, side * 0.24, 1.5), (mx - 0.05, side * 0.06, 1.15))
        bow_x = hull.x(1.0, 1.0)
        stretch(rod(0.004, m["rope"], parent=f), (mx, 0, 1.6), (bow_x - 0.08, 0, hull.deck(1.0) + 0.2))
        stretch(rod(0.004, m["rope"], parent=f), (mx, 0, 1.6), (-0.42, 0, zh))

        # The jack at the bow, the ensign at the stern, a capstan.
        jx = bow_x - 0.08
        jz = hull.deck(1.0)
        cylinder(0.007, 0.24, (jx, 0, jz + 0.12), m["timber"], verts=6, parent=f)
        self.jack = _Flag(m["paint"], f, (jx - 0.005, 0, jz + 0.235), 0.12, 0.08, segments=3)
        cylinder(0.028, 0.04, (0.95, 0, hull.deck_z(0.95) + 0.02), m["black"], verts=12, parent=f)
        for side in (1, -1):
            u = 0.95
            x, hh, z = hull.x(u, 0.85), hull.half(u, 0.85), hull.deck(u) * 0.85
            cylinder(0.014, 0.01, (x, side * (hh + 0.002), z), m["bore"], verts=10, rot=(math.pi / 2, 0, 0), parent=f)
        sx = hull.x(0.0, 1.0) + 0.06
        sz = hull.deck(0.0)
        staff = empty("staff", (sx, 0, sz), parent=f)
        staff.rotation_euler = (0, -0.22, 0)
        cylinder(0.009, 0.48, (0, 0, 0.24), m["timber"], verts=8, parent=staff)
        sphere(0.012, (0, 0, 0.485), m["gold"], subdiv=1, parent=staff)
        self.ensign = _Flag(m["paint"], staff, (-0.005, 0, 0.47), 0.26, 0.17, segments=5)

        # Smoke from the funnel.
        self.smoke = _Smoke(f, m["coal_smoke"], 12, seed=21, lumps=0.3)
        self.pose("idle", 0.0)

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _funnel_top(self):
        h = self.FUNNEL_TOP - self.zh
        fx, fy = self.FUNNEL
        return Vector((fx - math.sin(self.RAKE) * h, fy, self.zh + math.cos(self.RAKE) * h))

    def _smoke(self, t, drift, rise, spread):
        top = self._funnel_top()
        n = len(self.smoke.puffs)
        for i in range(n):
            age = (t + i / n) % 1.0
            wob = 0.025 * math.sin(2 * math.pi * (age * 1.5 + i * 0.37))
            at = top + Vector((drift * age**0.9, wob, rise * age**0.8))
            radius = 0.04 + spread * age**0.7
            alpha = 0.75 * _smooth(age / 0.12) * (1.0 - age) ** 1.5
            self.smoke.put(i, at, radius, alpha)

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        sailing = anim == "sail"
        if sailing:
            self.wake.pose(t)
        else:
            self.wake.clear()
        if sailing:
            f.location = (0, 0, 0.01 * s)
            f.rotation_euler = (0.006 * math.sin(2 * math.pi * t + 0.8), -0.012 * math.cos(2 * math.pi * t), 0)
            self._smoke(t, -0.95, 0.42, 0.13)
            self.pennant.pose(t, amp=0.15)
            self.ensign.pose(t, amp=0.18, droop=-0.08)
            self.jack.pose(t + 0.3, amp=0.2, droop=-0.05)
        else:
            f.location = (0, 0, 0.007 * s)
            f.rotation_euler = (0.016 * math.sin(2 * math.pi * t + 1.0), 0.006 * s, 0)
            self._smoke(t, -0.22, 0.62, 0.11)
            self.pennant.pose(t, amp=0.3, droop=0.3)
            self.ensign.pose(t, amp=0.25, droop=-0.55)
            self.jack.pose(t + 0.3, amp=0.25, droop=-0.5)


# Portraits framed for these looks (the plain units' framing is for taller
# engines): look-at target and framed size.
PORTRAIT_FRAMING = {
    "catapult": ((0.0, 0.0, 0.38), 2.25),
    "trebuchet": ((0.0, 0.0, 0.62), 2.85),
    "warship": ((0.0, 0.0, 0.62), 2.9),
}

UNITS = {"catapult": FieldGun, "trebuchet": SiegeCannon, "warship": Ironclad}
