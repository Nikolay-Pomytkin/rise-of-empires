"""The Modern era's units (the last tier of each line, about 1940 to today):
one look for every culture, in the team colour. `UNITS` maps each line's
sheet to its rig; `render_all` renders it as `<sheet>_modern`. A line this
module doesn't list keeps its plain look in the Modern era. See
`render_all.py`, "Eras".

- `Rifleman` (infantry): a soldier in a team field uniform under a dark
  load-bearing vest, a scrim-netted helmet, and an assault rifle with a
  fixed bayonet. Melee: one loop of `attack` is one bayonet thrust.
- `MachineGunner` (archer): a light machine gun on a bipod, fired in bursts
  kneeling, with a belt of rounds across his chest.
- `Commando` (scout): a team beret, a camouflage smock, a radio pack and a
  slung submachine gun.

Every design here is generic: no real army's uniform or real weapon.
"""

import math
import random

from mathutils import Euler, Vector

import army
import models
from army import _show
from industrial_units import _along, _emission, _no_shadow
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere


def gear_mats():
    """What the era's soldiers wear and carry, under names of their own
    (`kit.paint` keeps one material per name)."""
    return {
        "vest": paint("modfoot_vest", (0.25, 0.26, 0.19), (0.15, 0.16, 0.11), scale=16),
        "webbing": paint("modfoot_webbing", (0.2, 0.21, 0.15), (0.11, 0.12, 0.08), scale=20),
        "helmet": paint("modfoot_helmet", (0.33, 0.34, 0.25), (0.2, 0.21, 0.15), scale=9, roughness=0.75),
        "cover": paint("modfoot_helmet_cover", (0.42, 0.39, 0.28), (0.28, 0.26, 0.18), scale=14),
        "scrim": paint("modfoot_scrim", (0.46, 0.4, 0.27), (0.3, 0.25, 0.16), scale=30),
        "hessian": paint("modfoot_hessian", (0.36, 0.33, 0.2), (0.22, 0.2, 0.12), scale=24),
        "boots": paint("modfoot_boots", (0.12, 0.09, 0.07), (0.06, 0.045, 0.035), scale=8, roughness=0.5),
        "sole": paint("modfoot_sole", (0.07, 0.07, 0.07), (0.04, 0.04, 0.04), roughness=0.7),
        "pad": paint("modfoot_knee_pad", (0.16, 0.17, 0.13), (0.09, 0.09, 0.07), scale=10, roughness=0.6),
        "polymer": paint("modfoot_polymer", (0.15, 0.15, 0.14), (0.08, 0.08, 0.08), scale=14, roughness=0.6),
        "gunmetal": paint("modfoot_gunmetal", (0.17, 0.18, 0.19), (0.08, 0.085, 0.09), roughness=0.38, metallic=0.7),
        "brass": paint("modfoot_brass", (0.86, 0.66, 0.32), (0.64, 0.46, 0.18), roughness=0.3, metallic=0.75),
        "copper": paint("modfoot_copper", (0.72, 0.4, 0.22), (0.5, 0.26, 0.12), roughness=0.35, metallic=0.7),
        "olive": paint("modfoot_olive_can", (0.28, 0.3, 0.2), (0.17, 0.18, 0.12), scale=10, roughness=0.6),
        "lens": paint("modfoot_lens", (0.12, 0.16, 0.2), (0.05, 0.07, 0.09), roughness=0.1, metallic=0.4),
        "badge": paint("modfoot_badge", (0.8, 0.8, 0.78), (0.56, 0.56, 0.54), roughness=0.3, metallic=0.8),
        "smoke": paint("modfoot_smoke", (0.6, 0.6, 0.58), (0.46, 0.46, 0.45), scale=4, roughness=1.0),
        "edge": paint("modfoot_blade", (0.62, 0.64, 0.66), (0.42, 0.44, 0.46), roughness=0.3, metallic=0.7),
    }


def _camo(name, colours, scale):
    """Camouflage cloth: sharp-edged blotches of `colours` from coarse
    noise, with the fine weave bump `paint` gives every material."""
    mat = paint(name, colours[0], colours[-1], scale=scale)
    if mat.get("camo"):
        return mat
    ramp = next(n for n in mat.node_tree.nodes if n.type == "VALTORGB")
    noise = ramp.inputs["Fac"].links[0].from_node
    noise.inputs["Detail"].default_value = 2.0
    noise.inputs["Roughness"].default_value = 0.5
    if "Distortion" in noise.inputs:
        noise.inputs["Distortion"].default_value = 0.6
    cr = ramp.color_ramp
    cr.interpolation = "CONSTANT"
    cr.elements[0].position = 0.0
    cr.elements[0].color = (*colours[0], 1.0)
    cr.elements[1].position = 0.45
    cr.elements[1].color = (*colours[1], 1.0)
    for pos, colour in zip((0.51, 0.57), colours[2:]):
        e = cr.elements.new(pos)
        e.color = (*colour, 1.0)
    mat["camo"] = 1
    return mat


# Shared pieces -----------------------------------------------------------------


def _band(name, points, normals, width, thickness, mat, parent):
    """A flat strap along `points`, lying on a surface whose outward normal
    at each point is in `normals`."""
    mb = MeshBuilder(name)
    pts = [Vector(p) for p in points]
    loops = []
    for k, p in enumerate(pts):
        d = (pts[min(k + 1, len(pts) - 1)] - pts[max(k - 1, 0)]).normalized()
        n = Vector(normals[k]).normalized()
        n = (n - d * n.dot(d)).normalized()
        w = n.cross(d).normalized() * (width / 2)
        t = n * thickness
        loops.append([p - w, p + w, p + w + t, p - w + t])
    mb.loft(loops, mat)
    return mb.finish(parent=parent)


def _arms_in(rig, upper, lower, sleeve, skin, cuff=None, rolled=None):
    """Arms that bend at the elbow, `upper` from shoulder to elbow and
    `lower` from elbow to hand, sleeved to the wrist, or with the sleeves
    rolled above the elbow (`rolled`, the roll's material)."""
    rig.arms, rig.elbows = [], []
    for side in (-1, 1):
        p = empty(f"shoulder{side}", (0, rig.SHOULDER_Y * side, rig.SHOULDER_Z), parent=rig.body)
        e = empty(f"elbow{side}", (0, 0, -upper), parent=p)
        if rolled is None:
            cylinder(0.036, upper, (0, 0, -upper / 2 + 0.005), sleeve, verts=12, radius_top=0.042, parent=p)
            sphere(0.035, (0, 0, 0), sleeve, parent=e)  # the elbow, so a bend leaves no gap
            cylinder(0.031, lower - 0.07, (0, 0, -(lower - 0.07) / 2), sleeve, verts=12, radius_top=0.035, parent=e)
            ring(0.03, 0.008, (0, 0, -(lower - 0.075)), cuff or sleeve, parent=e)
            cylinder(0.023, 0.06, (0, 0, -(lower - 0.055)), skin, verts=10, parent=e)  # wrist
        else:
            cylinder(0.037, upper - 0.08, (0, 0, -(upper - 0.08) / 2 + 0.005), sleeve, verts=12, radius_top=0.042, parent=p)
            ring(0.038, 0.014, (0, 0, -(upper - 0.085)), rolled, parent=p)  # rolled up
            cylinder(0.031, 0.08, (0, 0, -upper + 0.04), skin, verts=12, parent=p)  # bare above the elbow
            sphere(0.031, (0, 0, 0), skin, parent=e)
            cylinder(0.026, lower - 0.03, (0, 0, -(lower - 0.03) / 2), skin, verts=12, radius_top=0.031, parent=e)
        sphere(0.032, (0.003, 0, -lower), skin, scale=(0.75, 0.55, 1.3), parent=e)  # hand
        sphere(0.013, (0.024, -0.01 * side, -lower + 0.017), skin, scale=(1.0, 1.0, 1.3), parent=e)  # thumb
        rig.arms.append(p)
        rig.elbows.append(e)


def _boots(rig, g, laces=True):
    """Lace-up combat boots over the plain citizen's, the trousers bloused
    into their tops."""
    for knee in rig.knees:
        K = lambda z: z + rig.KNEE  # noqa: E731
        cylinder(0.046, 0.15, (0, 0, K(-0.555)), g["boots"], verts=12, radius_top=0.048, parent=knee)
        ring(0.047, 0.006, (0, 0, K(-0.482)), g["sole"], parent=knee)  # the top's padded collar
        box((0.13, 0.066, 0.016), (0.034, 0, K(-0.652)), g["sole"], parent=knee)  # lug sole
        if laces:
            for z in (-0.6, -0.57, -0.54, -0.51):
                box((0.008, 0.04, 0.006), (0.046, 0, K(z)), g["sole"], parent=knee, bevel=False)


class _Shell:
    """A helmet's shell: an ellipsoid cap round (cx, 0, zc), `r` across and
    `stretch` times that front to back, `hz` high, its rim at the latitude
    `rim(a)` (`a` from the front toward the left), so it is cut higher over
    the brow than over the ears and the nape. `pt` finds a point on it, a
    little off it by `out`."""

    def __init__(self, cx, zc, r, hz, stretch=1.1, rim=None):
        self.cx, self.zc, self.r, self.hz, self.stretch = cx, zc, r, hz, stretch
        self.rim = rim or (lambda a: 0.33 * max(0.0, math.cos(a)) ** 1.5 - 0.36 * math.sin(a) ** 2 - 0.2 * max(0.0, -math.cos(a)) ** 2)

    def pt(self, a, phi, out=0.0):
        rr, c = self.r + out, math.cos(phi)
        return Vector((self.cx + self.stretch * rr * c * math.cos(a), rr * c * math.sin(a), self.zc + (self.hz + out) * math.sin(phi)))

    def normal(self, a, phi):
        return (self.pt(a, phi, 0.01) - self.pt(a, phi)).normalized()

    def build(self, name, mat, parent, t=0.008, segs=32, rings=9, flare=0.012):
        def loop(u, out):
            pts = []
            for i in range(segs):
                a = 2 * math.pi * i / segs
                lo = self.rim(a)
                pts.append(self.pt(a, lo + (1.54 - lo) * u, out + flare * (1 - u) ** 3))
            return pts

        us = [j / rings for j in range(rings + 1)]
        mb = MeshBuilder(name)
        mb.loft([loop(u, -t) for u in reversed(us)] + [loop(u, 0.0) for u in us], mat, smooth=True)
        return mb.finish(parent=parent)

    def band(self, name, mat, parent, phi0, phi1, out=0.006, t=0.005, segs=32):
        rows = [[self.pt(2 * math.pi * i / segs, phi, o) for i in range(segs)] for phi, o in ((phi0, out - t), (phi0, out), (phi1, out), (phi1, out - t))]
        mb = MeshBuilder(name)
        for a, b in zip(rows, rows[1:] + rows[:1]):
            mb.loft([a, b], mat, smooth=True, cap=False)
        return mb.finish(parent=parent)

    def net(self, name, mat, parent, lines=12, rows=(0.55, 0.9, 1.22), r=0.0028, out=0.005):
        mb = MeshBuilder(name)
        for i in range(lines):
            a = 2 * math.pi * (i + 0.5) / lines
            lo = self.rim(a) + 0.03
            mb.tube([self.pt(a, lo + (1.45 - lo) * k / 6, out) for k in range(7)], r, mat, sides=4)
        for phi in rows:
            mb.tube([self.pt(2 * math.pi * i / 32, phi, out) for i in range(33)], r, mat, sides=4)
        return mb.finish(parent=parent)


def _helmet(rig, g, team, scrim=True):
    """A combat helmet over the head: the shell, a team band round it, a
    chinstrap, and either a scrim net with hessian strips tucked into it
    or a plain cloth cover with goggles over the brim. Returns the shell."""
    b, h = rig.body, rig.HEAD
    shell = _Shell(-0.012, h + 0.012, 0.112, 0.108, stretch=1.1)
    shell.build("helmet", g["helmet"] if scrim else g["cover"], b)
    shell.band("helmet_band", team, b, 0.4, 0.55)
    if scrim:
        shell.net("scrim", g["scrim"], b)
        rng = random.Random(7)
        for i in range(11):
            a = 2 * math.pi * i / 11 + rng.uniform(-0.2, 0.2)
            phi = rng.uniform(max(0.62, shell.rim(a) + 0.2), 1.3)
            n = shell.normal(a, phi)
            tuft = sphere(0.016, shell.pt(a, phi, 0.008), g["hessian"] if i % 3 else g["scrim"], scale=(1.9, 0.65, 0.4), subdiv=1, parent=b)
            tuft.rotation_mode = "QUATERNION"
            tuft.rotation_quaternion = n.to_track_quat("Z", "X") @ Euler((0, 0, rng.uniform(0, math.pi))).to_quaternion()
    else:
        # Goggles over the brim on their strap.
        shell.band("goggle_strap", g["sole"], b, 0.64, 0.74, out=0.008)
        for side in (-1, 1):
            a = 0.36 * side
            n = shell.normal(a, 0.68)
            lens = cylinder(0.024, 0.016, shell.pt(a, 0.68, 0.016), g["sole"], verts=16, parent=b)
            lens.rotation_mode = "QUATERNION"
            lens.rotation_quaternion = n.to_track_quat("Z", "Y")
            glass = cylinder(0.019, 0.004, shell.pt(a, 0.68, 0.025), g["lens"], verts=16, parent=b)
            glass.rotation_mode = "QUATERNION"
            glass.rotation_quaternion = n.to_track_quat("Z", "Y")
    strap = MeshBuilder("chinstrap")
    strap.tube([(-0.006, 0.084, h), (0.02, 0.069, h - 0.06), (0.045, 0.036, h - 0.1), (0.05, 0.0, h - 0.108), (0.045, -0.036, h - 0.1), (0.02, -0.069, h - 0.06), (-0.006, -0.084, h)], 0.0042, g["webbing"], sides=5)
    strap.finish(parent=b)
    return shell


def _flash(parent, muzzle, size, spin, name="flash"):
    """A burst's flash at a muzzle, along +X: a hot core in a tongue of
    fire, forked into prongs by the flash hider."""
    core = _emission("modfoot_flash_core", (1.0, 0.86, 0.5), 1.7)
    fire = _emission("modfoot_flash_fire", (1.0, 0.42, 0.07), 1.1)
    f = empty(name, muzzle, parent=parent)
    sphere(0.05 * size, (0.075 * size, 0, 0), fire, scale=(2.2, 0.72, 0.72), subdiv=2, parent=f)
    sphere(0.03 * size, (0.045 * size, 0, 0), core, scale=(1.8, 0.9, 0.9), subdiv=2, parent=f)
    for i in range(4):
        a = spin + i * math.pi / 2
        out = Vector((0.45, math.cos(a), math.sin(a))).normalized()
        jet = cylinder(0.016 * size, 0.11 * size, out * 0.055 * size, fire, verts=6, radius_top=0.0, parent=f)
        jet.rotation_mode = "QUATERNION"
        jet.rotation_quaternion = out.to_track_quat("Z", "Y")
    _no_shadow(f)
    return f


# Weapons ------------------------------------------------------------------------


def _stock(name, mat, parent, prof):
    """A gun's stock along +X, its cross-section boxes (x, z0, z1, half width)."""
    mb = MeshBuilder(name)
    mb.loft([[(x, w, z0), (x, w, z1), (x, -w, z1), (x, -w, z0)] for x, z0, z1, w in prof], mat)
    return mb.finish(parent=parent)


RIFLE = 0.86  # butt to muzzle


def assault_rifle(g, parent, bayonet=True):
    """An assault rifle along +X from its butt at the pivot: a polymer
    stock, a steel receiver with a rail and a small sight, a pistol grip, a
    curved magazine, a ribbed handguard, a barrel with a muzzle device, a
    sling, and a knife bayonet under the muzzle. Returns the muzzle's
    point."""
    poly, metal = g["polymer"], g["gunmetal"]
    _stock("ar_stock", poly, parent, [(0.0, -0.058, 0.024, 0.019), (0.05, -0.054, 0.026, 0.019), (0.19, -0.03, 0.02, 0.016), (0.23, -0.024, 0.02, 0.016)])
    box((0.01, 0.04, 0.086), (0.004, 0, -0.017), g["sole"], parent=parent, bevel=False)  # butt pad
    box((0.26, 0.036, 0.058), (0.35, 0, 0.0), metal, parent=parent)  # receiver
    box((0.3, 0.024, 0.012), (0.4, 0, 0.034), metal, parent=parent, bevel=False)  # rail
    box((0.06, 0.03, 0.032), (0.36, 0, 0.056), metal, parent=parent)  # sight
    cylinder(0.015, 0.03, (0.395, 0, 0.058), g["lens"], verts=12, rot=(0, math.pi / 2, 0), parent=parent)
    box((0.03, 0.028, 0.085), (0.27, 0, -0.068), poly, rot=(0, 0.32, 0), parent=parent)  # pistol grip
    box((0.06, 0.006, 0.006), (0.31, 0, -0.05), metal, parent=parent, bevel=False)  # trigger guard
    mag = MeshBuilder("ar_mag")
    loops = []
    for i in range(6):
        u = i / 5
        x, z = 0.41 + 0.06 * u * u, -0.025 - 0.14 * u
        loops.append([(x - 0.022, 0.011, z), (x + 0.022, 0.011, z), (x + 0.022, -0.011, z), (x - 0.022, -0.011, z)])
    mag.loft(loops, poly, smooth=False)
    mag.finish(parent=parent)
    cylinder(0.023, 0.2, (0.58, 0, 0.004), poly, verts=10, rot=(0, math.pi / 2, 0), parent=parent)  # handguard
    for x in (0.52, 0.56, 0.6, 0.64):
        ring(0.023, 0.0035, (x, 0, 0.004), poly, rot=(0, math.pi / 2, 0), segments=10, parent=parent)
    cylinder(0.009, 0.18, (0.77, 0, 0.006), metal, verts=8, rot=(0, math.pi / 2, 0), parent=parent)  # barrel
    box((0.02, 0.02, 0.05), (0.7, 0, 0.026), metal, parent=parent)  # front sight
    cylinder(0.013, 0.05, (0.84, 0, 0.006), metal, verts=8, rot=(0, math.pi / 2, 0), parent=parent)  # muzzle device
    sling = MeshBuilder("ar_sling")
    sling.tube([(0.04, 0, -0.05), (0.3, 0, -0.11), (0.6, 0, -0.04)], 0.0055, g["webbing"], sides=4)
    sling.finish(parent=parent)
    if bayonet:
        box((0.09, 0.016, 0.022), (0.79, 0, -0.022), metal, parent=parent)  # its grip, on the lug
        blade = MeshBuilder("bayonet")
        blade.loft(
            [
                [(0.835, 0.003, -0.034), (0.835, 0.003, -0.012), (0.835, -0.003, -0.012), (0.835, -0.003, -0.034)],
                [(0.96, 0.002, -0.032), (0.96, 0.002, -0.014), (0.96, -0.002, -0.014), (0.96, -0.002, -0.032)],
                [(1.01, 0.0005, -0.016), (1.01, 0.0005, -0.014), (1.01, -0.0005, -0.014), (1.01, -0.0005, -0.016)],
            ],
            g["edge"],
        )
        blade.finish(parent=parent)
    return Vector((RIFLE, 0, 0.006))


LMG = 1.02  # butt to muzzle
BIPOD = 0.8  # where the bipod hinges, from the butt
PORT = (0.4, -0.03, 0.006)  # the ejection port


def machine_gun(g, parent):
    """A light machine gun along +X from its butt at the pivot: a polymer
    stock, a long receiver with a feed cover, a pistol grip, an ammunition
    box under it on the left feeding a belt into the gun, a barrel in a
    vented heat shield with a carrying handle, a slotted flash hider, and a
    bipod whose legs fold. Returns the bipod's legs (pivots: turn them
    about Y to open, X to splay) and the muzzle's point."""
    poly, metal = g["polymer"], g["gunmetal"]
    _stock("lmg_stock", poly, parent, [(0.0, -0.066, 0.026, 0.021), (0.05, -0.062, 0.03, 0.021), (0.18, -0.032, 0.026, 0.018), (0.23, -0.026, 0.026, 0.019)])
    box((0.01, 0.044, 0.096), (0.004, 0, -0.02), g["sole"], parent=parent, bevel=False)  # butt pad
    box((0.3, 0.05, 0.072), (0.37, 0, 0.0), metal, parent=parent)  # receiver
    box((0.16, 0.054, 0.018), (0.41, 0, 0.044), metal, parent=parent)  # feed cover
    box((0.025, 0.04, 0.03), (0.3, 0, 0.05), metal, parent=parent)  # rear sight
    box((0.032, 0.03, 0.09), (0.27, 0, -0.074), poly, rot=(0, 0.3, 0), parent=parent)  # pistol grip
    box((0.06, 0.006, 0.006), (0.31, 0, -0.054), metal, parent=parent, bevel=False)  # trigger guard
    # The ammunition box, and the belt from it into the feed tray.
    box((0.11, 0.072, 0.1), (0.43, 0.035, -0.088), g["olive"], parent=parent)
    box((0.116, 0.078, 0.014), (0.43, 0.035, -0.04), g["olive"], parent=parent)  # its lid
    belt = MeshBuilder("lmg_belt")
    for i in range(5):
        u = i / 4
        y, z = 0.072 - 0.032 * u + 0.022 * math.sin(math.pi * u), -0.036 + 0.062 * u
        belt.tube([(0.405, y, z), (0.45, y, z)], 0.0065, g["brass"], sides=6)
        belt.tube([(0.45, y, z), (0.468, y, z)], 0.0055, g["copper"], sides=6, radius_end=0.0015)
        belt.box((0.418, y + 0.002, z), (0.014, 0.008, 0.014), g["sole"])  # link
    belt.finish(parent=parent)
    # The barrel, in its heat shield, with the gas tube under it.
    cylinder(0.027, 0.2, (0.62, 0, 0.006), poly, verts=12, rot=(0, math.pi / 2, 0), parent=parent)
    for x in (0.55, 0.59, 0.63, 0.67):
        box((0.018, 0.058, 0.01), (x, 0, 0.03), g["sole"], parent=parent, bevel=False)  # vents
    cylinder(0.012, 0.26, (0.85, 0, 0.008), metal, verts=8, rot=(0, math.pi / 2, 0), parent=parent)
    cylinder(0.008, 0.26, (0.74, 0, -0.022), metal, verts=8, rot=(0, math.pi / 2, 0), parent=parent)
    handle = MeshBuilder("lmg_handle")
    handle.tube([(0.56, 0, 0.034), (0.58, 0, 0.085), (0.66, 0, 0.088), (0.68, 0, 0.034)], 0.007, poly, sides=6)
    handle.finish(parent=parent)
    box((0.015, 0.008, 0.045), (0.95, 0, 0.032), metal, parent=parent, bevel=False)  # front sight
    cylinder(0.017, 0.06, (0.99, 0, 0.008), metal, verts=8, rot=(0, math.pi / 2, 0), parent=parent)  # flash hider
    for a in (0.0, 1.57, 3.14, 4.71):
        box((0.04, 0.004, 0.004), (1.0, 0.017 * math.cos(a), 0.008 + 0.017 * math.sin(a)), g["sole"], parent=parent, bevel=False)
    # The bipod: a clamp, and two legs along +X from their hinges.
    cylinder(0.016, 0.03, (BIPOD, 0, -0.02), metal, verts=8, rot=(0, math.pi / 2, 0), parent=parent)
    legs = []
    for side in (-1, 1):
        leg = empty("bipod_leg", (BIPOD, 0.012 * side, -0.03), parent=parent)
        leg.rotation_mode = "YXZ"
        cylinder(0.0065, 0.2, (0.1, 0, 0), metal, verts=6, rot=(0, math.pi / 2, 0), parent=leg)
        cylinder(0.0045, 0.08, (0.22, 0, 0), metal, verts=6, rot=(0, math.pi / 2, 0), parent=leg)  # the extension
        sphere(0.01, (0.26, 0, 0), g["sole"], scale=(0.8, 1.2, 1.2), subdiv=1, parent=leg)  # foot
        legs.append((leg, side))
    return legs, Vector((LMG, 0, 0.008))


def _bipod(legs, fold, splay):
    for leg, side in legs:
        leg.rotation_euler = (splay * side, fold, 0)
        leg.scale.x = 1


def smg(g, parent):
    """A compact submachine gun along +X from the back of its receiver at
    the pivot: a round receiver, a short shrouded barrel, a pistol grip, a
    straight magazine and a wire stock folded along its right side."""
    poly, metal = g["polymer"], g["gunmetal"]
    cylinder(0.021, 0.25, (0.125, 0, 0), metal, verts=12, rot=(0, math.pi / 2, 0), parent=parent)  # receiver
    cylinder(0.024, 0.1, (0.3, 0, 0), metal, verts=12, rot=(0, math.pi / 2, 0), parent=parent)  # shroud
    for x in (0.27, 0.3, 0.33):
        ring(0.024, 0.004, (x, 0, 0), g["sole"], rot=(0, math.pi / 2, 0), segments=10, parent=parent)
    cylinder(0.008, 0.04, (0.37, 0, 0), metal, verts=8, rot=(0, math.pi / 2, 0), parent=parent)  # muzzle
    box((0.028, 0.026, 0.08), (0.08, 0, -0.055), poly, rot=(0, 0.25, 0), parent=parent)  # pistol grip
    box((0.03, 0.016, 0.13), (0.19, 0, -0.08), metal, rot=(0, -0.08, 0), parent=parent)  # magazine
    box((0.02, 0.012, 0.03), (0.04, 0, 0.026), metal, parent=parent)  # rear sight
    stock = MeshBuilder("smg_stock")
    for y in (-0.028, -0.04):
        stock.tube([(0.0, y, 0.0), (0.22, y, 0.005)], 0.004, metal, sides=5)
    stock.tube([(0.22, -0.028, 0.005), (0.22, -0.04, 0.005)], 0.004, metal, sides=5)
    stock.finish(parent=parent)
    box((0.006, 0.04, 0.06), (0.22, -0.034, -0.02), metal, parent=parent, bevel=False)  # its butt plate, folded


# Soldiers ------------------------------------------------------------------------


class _Trooper(army._Armed):
    """A modern soldier on the armed rig, holding a gun in both hands: the
    right on its pistol grip, the left under its fore-end."""

    BUILDS = False
    GRIP = 0.27  # the pistol grip, from the butt
    LIFT = 0.064  # the gun's line above the right hand
    FORE = 0.55  # the left hand, from the butt
    UNDER = 0.034  # the left hand below the line
    RIGHT_POLE = (-0.3, -0.4, -0.22)  # the right elbow bows back, out and down
    LEFT_POLE = (-0.2, 0.45, -0.4)

    def __init__(self, culture="european", mounted=False):
        self.gear = gear_mats()
        super().__init__(culture, mounted)

    def _legs(self, m):
        g = self.gear
        super()._legs({**m, "trousers": m["team"], "leather": g["boots"], "door": g["sole"]})
        for side, hip, knee in zip((-1, 1), self.legs, self.knees):
            # Cargo pockets on the thighs, and knee pads.
            box((0.075, 0.024, 0.085), (0.004, 0.058 * side, -0.17), m["team"], parent=hip)
            box((0.08, 0.028, 0.026), (0.004, 0.06 * side, -0.122), m["team"], parent=hip)  # flap
            sphere(0.045, (0.038, 0, -0.012), g["pad"], scale=(0.55, 1.05, 1.25), parent=knee)
            ring(0.046, 0.006, (0.0, 0, -0.04), g["webbing"], parent=knee)
            ring(0.045, 0.009, (0, 0, -0.14), m["team"], parent=knee)  # bloused over the boot
        _boots(self, g)

    def _gun_frame(self, gun, butt, pitch, yaw):
        """Put a gun's butt at `butt`, turned (pitch, yaw) (root
        coordinates). Returns its frame in the root's coordinates."""
        gun.location = self._local(butt)
        gun.rotation_euler = self._turn((0, pitch, yaw))
        return self.body.matrix_basis @ gun.matrix_basis

    def _grips(self, frame, fore=True):
        """The hands on a gun placed at `frame`."""
        right = frame @ Vector((self.GRIP, 0, -self.LIFT))
        self._ik(-1, right, right + Vector(self.RIGHT_POLE))
        if fore:
            left = frame @ Vector((self.FORE, 0, -self.UNDER))
            self._ik(1, left, left + Vector(self.LEFT_POLE))

    def _hold_at(self, gun, hand, pitch, yaw, fore=True):
        """The right hand at `hand` on the grip, the gun turned (pitch, yaw)
        (root coordinates), the left under its fore-end."""
        turn = Euler((0, pitch, yaw)).to_matrix()
        butt = Vector(hand) - turn @ Vector((self.GRIP, 0, -self.LIFT))
        frame = self._gun_frame(gun, butt, pitch, yaw)
        self._grips(frame, fore)
        return frame

    def _webbing_belt(self, m, z=0.78):
        b, g = self.body, self.gear
        cylinder(0.134, 0.042, (0, 0, z), g["webbing"], verts=20, parent=b)
        box((0.012, 0.05, 0.036), (0.135, 0, z), g["sole"], parent=b)  # buckle
        # A canteen behind the right hip, a pouch behind the left.
        cylinder(0.04, 0.1, (-0.08, -0.12, z - 0.06), g["olive"], verts=14, parent=b).scale = (0.7, 1.0, 1.0)
        cylinder(0.014, 0.02, (-0.08, -0.12, z + 0.0), g["sole"], verts=8, parent=b)
        box((0.07, 0.05, 0.08), (-0.09, 0.115, z - 0.05), g["webbing"], rot=(0, 0, 0.55), parent=b)


class Rifleman(_Trooper):
    """The infantryman of the Modern era: a field jacket and trousers in the
    team colour under a dark load-bearing vest hung with magazine pouches, a
    helmet in a scrim net with a team band and strips of hessian, combat
    boots and knee pads, and an assault rifle with a fixed bayonet.

    He stands with the rifle at the port, carries it at the low ready on
    the march, and one loop of `attack` is one bayonet thrust: from the
    guard, drawn back, driven forward in a lunge, recovered. Rowing, the
    rifle is slung across his back."""

    def _torso(self, m):
        b, team, g = self.body, m["team"], self.gear
        cylinder(0.138, 0.14, (0, 0, 0.7), team, verts=20, radius_top=0.128, parent=b)  # the jacket's skirt
        cylinder(0.124, 0.34, (0, 0, 0.93), team, verts=20, radius_top=0.113, parent=b)  # jacket
        sphere(0.118, (0, 0, 1.055), team, scale=(0.84, 1.42, 0.45), parent=b)  # shoulders
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.05, 0.05, (0, 0, 1.115), team, verts=14, radius_top=0.046, parent=b)  # collar
        for side in (-1, 1):  # pockets on the skirt
            a = 0.5 * side
            box((0.012, 0.06, 0.06), (0.138 * math.cos(a), 0.138 * math.sin(a), 0.69), team, rot=(0, -0.08, a), parent=b)
        # The vest, its shoulder straps, and what hangs on it.
        cylinder(0.138, 0.25, (0, 0, 0.925), g["vest"], verts=24, radius_top=0.128, parent=b)
        for side in (-1, 1):
            y = 0.085 * side
            pts = [(0.128, y, 1.03), (0.09, y, 1.085), (0.0, y, 1.112), (-0.09, y, 1.085), (-0.128, y, 1.03)]
            _band("vest_strap", pts, [(p[0], 0, p[2] - 0.98) for p in pts], 0.052, 0.014, g["vest"], b)
        for y in (-0.056, 0.0, 0.056):  # magazine pouches
            a = math.atan2(y, 0.13)
            x = math.sqrt(0.136**2 - y * y)
            box((0.034, 0.05, 0.088), (x + 0.016, y, 0.865), g["vest"], rot=(0, 0, a), parent=b)
            box((0.04, 0.054, 0.026), (x + 0.019, y, 0.912), g["webbing"], rot=(0, 0, a), parent=b)  # flap
        box((0.024, 0.11, 0.06), (0.142, 0, 0.99), g["vest"], parent=b)  # admin pouch
        box((0.006, 0.05, 0.026), (0.156, 0.022, 1.0), team, parent=b, bevel=False)  # a team patch
        box((0.06, 0.04, 0.11), (0.005, 0.15, 0.9), g["webbing"], parent=b)  # radio pouch, left
        cylinder(0.008, 0.08, (0.005, 0.155, 0.99), g["sole"], verts=6, parent=b)  # its aerial
        box((0.04, 0.18, 0.22), (-0.15, 0, 0.93), g["vest"], parent=b)  # water pouch, behind
        self._webbing_belt(m)

    def _hat(self, m):
        _helmet(self, self.gear, m["team"], scrim=True)

    def _arms(self, m):
        _arms_in(self, self.UPPER, self.LOWER, m["team"], m["skin"])

    def _tool(self, m):
        g = self.gear
        self.tool = []
        self.gun = empty("rifle", parent=self.body)
        assault_rifle(g, self.gun)
        # Slung across the back for rowing, from the right hip up past the
        # left shoulder, clear of the head.
        self.slung = empty("slung", (-0.2, -0.28, 0.5), parent=self.body)
        self.slung.rotation_euler = _along((-0.02, 0.78, 0.34))
        assault_rifle(g, self.slung)

    def pose(self, anim, t):
        self._straighten()
        models.Citizen.pose(self, anim, t)  # the boat, and rowing
        _show(self.gun, anim != "row")
        _show(self.slung, anim == "row")
        if anim == "row":
            return
        s = math.sin(2 * math.pi * t)
        if anim == "idle":
            # At the port: across the chest, the grip by the right hip and
            # the bayonet up past the left shoulder.
            self._stand(0.645, 0.02, -0.08, feet=(-0.03, 0.06))
            bob = 0.004 * s
            self.body.location.z += bob
            self._hold_at(self.gun, (0.2, -0.1, 0.84 + bob), -0.58 + 0.01 * s, 1.02)
        elif anim == "walk":
            # At the low ready: the butt in the shoulder, the muzzle down
            # and ahead, across the body.
            self._unbend_knees()
            swing = math.radians(26) * s
            self._set_legs(swing, -swing)
            bob = 0.03 * abs(math.cos(2 * math.pi * t))
            self._set_body(bob, math.radians(4), -0.12)
            self._hold_at(self.gun, (0.25, -0.13, 0.9 + bob), 0.4, 0.46)
        elif anim == "attack":
            self._thrust(t)

    def _thrust(self, t):
        # Load the trailing leg and drive through the front foot. The
        # chest follows the blade for one frame before the hands recover.
        k = army._melee_keys([
            (0, dict(stance=(.590, 0, .114, -.490), hand=(.147, -.196, .831), aim=(-.210, .204))),
            (3/18, dict(stance=(.561, -.057, .071, -.658), hand=(.029, -.231, .777), aim=(-.289, .299))),
            (5/18, dict(stance=(.546, -.082, .083, -.730), hand=(-.049, -.254, .753), aim=(-.218, .286))),
            (7/18, dict(stance=(.521, .023, .244, -.600), hand=(.158, -.238, .805), aim=(-.110, .178))),
            (9/18, dict(stance=(.507, .158, .311, -.512), hand=(.438, -.237, .870), aim=(-.045, .087))),
            (10/18, dict(stance=(.505, .162, .331, -.479), hand=(.416, -.241, .879), aim=(-.040, .092))),
            (12/18, dict(stance=(.521, .093, .304, -.450), hand=(.246, -.237, .859), aim=(-.133, .154))),
            (15/18, dict(stance=(.560, -.017, .149, -.582), hand=(.076, -.214, .797), aim=(-.260, .286))),
        ], t)
        hip, shift, lean, twist = k["stance"]
        self._stand(hip, lean, twist, feet=(-.211 - shift, .25 - shift))
        self.body.location.x += shift
        self.head.rotation_euler = (0, -.74 * lean, -.85 * twist)
        for leg, knee, ankle in zip(self.legs, self.knees, self.ankles):
            leg.location.x = shift
            ankle.rotation_euler.y = -leg.rotation_euler.y - knee.rotation_euler.y

        pitch, yaw = k["aim"]
        hand = Vector(k["hand"])
        turn = Euler((0, pitch, yaw)).to_matrix()
        butt = hand - turn @ Vector((self.GRIP, 0, -self.LIFT))
        frame = self._gun_frame(self.gun, butt, pitch, yaw)
        along = self.gun.matrix_basis.to_3x3()
        trigger = along @ Vector((math.sin(.32), 0, math.cos(.32)))
        self._ik(-1, hand, (-.48, -.96, .69), trigger, upper_roll=-.9)
        fore = frame @ Vector((self.FORE, 0, -self.UNDER))
        self._ik(1, fore, (.33, .26, .77), along.col[0], upper_roll=.9)


# The Machine Gunner ---------------------------------------------------------------


# Time is in the new 27 fps frames. Preserve the two rates of fire, rounding
# each shot from the old 12 fps clock to its nearest sample. The muzzle
# rises first and the body absorbs the impulse a little later. Ease through
# a low correction before returning to the sight picture at the loop seam.
def _recoil(keys, t):
    curve = [(i / 18, dict(force=(kick, shoulder))) for i, kick, shoulder in keys]
    return army._melee_keys(curve, t)["force"]


def _firing_pose(actor, t):
    """Shoulder the stock, then turn the barrel independently of the chest."""
    kick, shoulder = _recoil(actor.RECOIL, t)
    lean = .265 - .067 * shoulder
    twist = -.81 - .035 * shoulder
    actor._sit(.362, lean, twist)
    actor.head.rotation_euler = (-.22, -.56 * lean - .035 * kick, -twist)
    butt = Vector((.072 - .017 * kick, -.11, 1.101 + .006 * kick))
    frame = Euler((0, -.012 - .062 * kick, .014 * kick)).to_matrix().to_4x4()
    frame.translation = actor.body.matrix_basis @ butt
    return frame


def _fire_burst(actor, t):
    """Keep the brass on free trajectories, both palms on the gun, and the
    telescopic bipod on the same two points throughout the burst."""
    from miniature_citizen import TOE

    age = (t % 1) * 18
    for i, (case, shot) in enumerate(zip(actor.cases, actor.SHOTS)):
        a = age - shot
        _show(case, 0 <= a < 8)
        if not case.hide_render:
            port = _firing_pose(actor, shot / 18) @ Vector(PORT)
            case.location = port + Vector((-.016 * a, -(.048 + .006 * i) * a, .05 * a - .018 * a * a))
            case.rotation_euler = (.71 * i, .64 * a, .87 * a)

    frame = _firing_pose(actor, t)
    # Right knee down, the toe of the trailing boot planted. Level the
    # leading sole. The hips stay fixed as the shoulders take the recoil.
    for i, (x, height, pitch) in enumerate(((-.39, TOE[0], math.pi / 2), (.32, 0, 0))):
        thigh, knee = actor._leg_to(x, height - actor.legs[i].location.z)
        actor.legs[i].rotation_euler = (0, thigh, 0)
        actor.knees[i].rotation_euler = (0, knee, 0)
        actor.ankles[i].rotation_euler = (0, pitch - thigh - knee, 0)

    local = actor.body.matrix_basis.inverted() @ frame
    if actor.gun.parent == actor.body:
        actor.gun.matrix_basis = local
    else:
        # The Legion gun hangs from a grip pivot, not directly from the body.
        actor.weapon.matrix_basis = local @ actor.gun.matrix_basis.inverted()
    right = frame @ Vector((.27, 0, -.07))
    left = frame @ Vector((.523, 0, -.032))
    axes = local.to_3x3()
    actor._ik(-1, right, right + Vector((-.14, -.5, -.33)), axes @ Vector((math.sin(.3), 0, math.cos(.3))))
    actor._ik(1, left, left + Vector((.02, .38, -.34)), axes.col[0], upper_roll=.65)
    inverse = frame.inverted()
    for leg, side in actor.bipod:
        to_ground = inverse @ Vector((.933, -.21 + .193 * side, .012)) - leg.location
        leg.rotation_euler = to_ground.to_track_quat("X", "Z").to_euler("YXZ")
        leg.scale.x = to_ground.length / .26
    return age


# Smoke from the first muzzle position, independent of the gun's climb.
# (along, across, height, initial radius, birth in 27 fps frames)
SMOKE = [(.02, 0, 0, .036, 2), (.08, .015, .01, .042, 2), (.04, -.02, .02, .04, 4),
         (.12, .01, .03, .036, 4), (.06, 0, .03, .034, 7)]


# The belt of rounds on the gunner (body coordinates): over the right
# shoulder, down across the chest to the left hip and round the back.
BANDOLIER = [(0.0, -0.092, 1.116), (0.1, -0.072, 1.062), (0.132, -0.02, 0.97), (0.135, 0.05, 0.87), (0.108, 0.112, 0.795), (0.0, 0.15, 0.765), (-0.108, 0.112, 0.795), (-0.135, 0.05, 0.87), (-0.132, -0.02, 0.97), (-0.1, -0.072, 1.062)]


def _loop_along(points, spacing):
    """Points `spacing` apart round the closed Catmull-Rom curve through
    `points`, each with the curve's direction there."""
    pts = [Vector(p) for p in points]
    n = len(pts)
    dense = []
    for i in range(n):
        p0, p1, p2, p3 = pts[i - 1], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]
        for k in range(20):
            u = k / 20
            dense.append(0.5 * (2 * p1 + (p2 - p0) * u + (2 * p0 - 5 * p1 + 4 * p2 - p3) * u * u + (3 * p1 - p0 - 3 * p2 + p3) * u**3))
    out, carry = [], 0.0
    for a, b in zip(dense, dense[1:] + dense[:1]):
        seg = (b - a).length
        while carry <= seg:
            out.append((a.lerp(b, carry / seg), (b - a).normalized()))
            carry += spacing
        carry -= seg
    return out


def gunner_mats():
    return {
        "roll": paint("modfoot_sleeve_roll", (0.74, 0.74, 0.72), (0.6, 0.6, 0.58), scale=10),
    }


class MachineGunner(_Trooper):
    """The gunner of the line that once had bows: a team field uniform with
    the sleeves rolled up, webbing braces and belt, a belt of brass rounds
    over his shoulder and across his chest, a helmet in a cloth cover with
    a team band and goggles over the brim, and a light machine gun with an
    ammunition box and a bipod.

    He stands with the gun at the port and carries it so. To fire he kneels
    with the bipod open, and one loop of `attack` is one burst: the game
    plays it once per blow and holds its last frame, and draws the bullets
    itself. Three shots flash as the muzzle rides
    up, smoke drifts from the muzzle and spent cases spin out to the right;
    the last frame is the aim again. Rowing, the gun is slung across his
    back."""

    LIFT = 0.07
    FORE = 0.56
    UNDER = 0.04
    RIGHT_POLE = (-0.3, -0.5, 0.05)
    SHOTS = (0, 2, 5)
    RECOIL = (
        (0, 0, 0), (1, .83, .54), (2, .23, .65), (3, .96, .79),
        (4, .72, .87), (5, .32, .59), (6, 1.14, .88), (7, .86, 1.08),
        (9, .13, .61), (12, -.32, -.16), (15, -.088, -.071),
    )

    def __init__(self, culture="european", mounted=False):
        self.dress = gunner_mats()
        super().__init__(culture, mounted)

    def _torso(self, m):
        b, team, g = self.body, m["team"], self.gear
        cylinder(0.138, 0.14, (0, 0, 0.7), team, verts=20, radius_top=0.128, parent=b)  # the jacket's skirt
        cylinder(0.124, 0.34, (0, 0, 0.93), team, verts=20, radius_top=0.113, parent=b)  # jacket
        sphere(0.118, (0, 0, 1.055), team, scale=(0.84, 1.42, 0.45), parent=b)  # shoulders
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.05, 0.05, (0, 0, 1.115), team, verts=14, radius_top=0.046, parent=b)  # collar
        for side in (-1, 1):
            # Breast pockets with flaps.
            box((0.012, 0.056, 0.064), (0.117, 0.058 * side, 0.96), team, rot=(0, -0.08, 0), parent=b)
            box((0.016, 0.062, 0.022), (0.12, 0.058 * side, 0.994), team, rot=(0, -0.08, 0), parent=b)
        self._webbing_belt(m)
        # Braces from the belt over the shoulders, crossed behind.
        for side in (-1, 1):
            y = 0.075 * side
            front = [(0.13, y, 0.8), (0.124, y, 0.95), (0.1, y, 1.06), (0.03, y, 1.112), (-0.06, y * 0.9, 1.1), (-0.11, y * 0.4, 1.0), (-0.128, -y * 0.5, 0.86), (-0.132, -y, 0.8)]
            _band("braces", front, [(p[0], p[1] * 0.3, max(0.0, p[2] - 0.98)) for p in front], 0.03, 0.008, g["webbing"], b)
        # Pouches for spare boxes on the belt, at the front.
        for side in (-1, 1):
            a = 0.62 * side
            box((0.04, 0.07, 0.07), (0.15 * math.cos(a), 0.15 * math.sin(a), 0.77), g["webbing"], rot=(0, 0, a), parent=b)
            box((0.046, 0.074, 0.022), (0.152 * math.cos(a), 0.152 * math.sin(a), 0.81), g["olive"], rot=(0, 0, a), parent=b)
        # A belt of rounds from the right shoulder down across the chest to
        # the left hip and round the back.
        rounds = MeshBuilder("ammo_belt")
        for p, d in _loop_along(BANDOLIER, 0.021):
            n = Vector((p.x, p.y, 2.2 * max(0.0, p.z - 1.0)))
            across = n.cross(d).normalized()
            n.normalize()
            base = p + n * 0.009
            rounds.tube([base - across * 0.02, base + across * 0.014], 0.0062, g["brass"], sides=6)
            rounds.tube([base + across * 0.014, base + across * 0.028], 0.0052, g["copper"], sides=6, radius_end=0.0015)
            rounds.box(p + n * 0.003 - across * 0.008, (0.012, 0.012, 0.012), g["sole"])
        rounds.finish(parent=b)

    def _hat(self, m):
        _helmet(self, self.gear, m["team"], scrim=False)

    def _arms(self, m):
        _arms_in(self, self.UPPER, self.LOWER, m["team"], m["skin"], rolled=self.dress["roll"])

    def _tool(self, m):
        g = self.gear
        self.tool = []
        self.gun = empty("machine_gun", parent=self.body)
        self.bipod, self.muzzle = machine_gun(g, self.gun)
        self.flashes = [_flash(self.gun, self.muzzle, size, spin, name=f"flash{i}") for i, (size, spin) in enumerate(((1.35, 0.3), (1.1, 1.0), (0.85, 0.6)))]
        # Slung across the back for rowing.
        self.slung = empty("slung", (-0.21, -0.28, 0.48), parent=self.body)
        self.slung.rotation_euler = _along((-0.02, 0.8, 0.3))
        self.slung_bipod, _ = machine_gun(g, self.slung)
        # Smoke and spent cases, placed in the root's frame: they stay where
        # the burst was as the gun moves.
        self.puffs = []
        for _ in SMOKE:
            puff = sphere(1.0, (0, 0, 0), g["smoke"], subdiv=2, parent=self.root)
            _no_shadow(puff)
            self.puffs.append(puff)
        self.cases = []
        for _ in self.SHOTS:
            case = empty("case", parent=self.root)
            cylinder(0.009, 0.042, (0, 0, 0), g["brass"], verts=8, parent=case)
            self.cases.append(case)

    def _burst(self, t):
        muzzle = _firing_pose(self, 0) @ self.muzzle
        age = _fire_burst(self, t)
        for flash, shot in zip(self.flashes, self.SHOTS):
            _show(flash, shot <= age < shot + 1)
        for puff, (along, out, up, r, born) in zip(self.puffs, SMOKE):
            a = age - born
            puff.hide_render = not 0 <= a < 6
            if not puff.hide_render:
                puff.location = muzzle + Vector((along * (.8 + .18 * a), -out * (1 + .44 * a), up + .014 * a))
                puff.scale = (r * (.6 + .18 * a),) * 3

    def pose(self, anim, t):
        self._straighten()
        models.Citizen.pose(self, anim, t)  # the boat, and rowing
        _show(self.gun, anim != "row")
        _show(self.slung, anim == "row")
        for f in self.flashes:
            _show(f, False)
        for obj in self.puffs + self.cases:
            _show(obj, False)
        _bipod(self.bipod, -0.04, 0.05)
        _bipod(self.slung_bipod, -0.04, 0.05)
        if anim == "row":
            return
        s = math.sin(2 * math.pi * t)
        if anim == "idle":
            # At the port: across the body, the butt by the right hip and
            # the muzzle up past the left shoulder.
            self._stand(0.645, 0.02, 0.0, feet=(-0.03, 0.05))
            bob = 0.004 * s
            self.body.location.z += bob
            frame = self._gun_frame(self.gun, Vector((0.13, -0.23, 0.66 + bob)), -0.72 + 0.01 * s, 1.15)
            self._grips(frame)
        elif anim == "walk":
            self._unbend_knees()
            swing = math.radians(24) * s
            self._set_legs(swing, -swing)
            bob = 0.03 * abs(math.cos(2 * math.pi * t))
            self._set_body(bob, math.radians(5))
            frame = self._gun_frame(self.gun, Vector((0.17, -0.23, 0.7 + bob)), -0.66, 1.08)
            self._grips(frame)
        elif anim == "attack":
            self._burst(t)


# The Commando ---------------------------------------------------------------------


def commando_mats():
    return {
        "camo": _camo("modfoot_camo", [(0.42, 0.4, 0.27), (0.25, 0.3, 0.17), (0.24, 0.17, 0.1), (0.08, 0.08, 0.07)], 7.0),
        "radio": paint("modfoot_radio", (0.24, 0.26, 0.18), (0.14, 0.15, 0.1), scale=8, roughness=0.6),
    }


class Commando(models.Scout):
    """The scout of the Modern era: a commando in a beret in the team colour
    pulled down to the right over a badge, a camouflage smock with a team
    scarf at the throat, team trousers bloused into boots, a radio pack on
    his back with its aerial up, its handset clipped to a strap, and a
    compact submachine gun slung across his chest. Like the scout, he rows
    and never fights."""

    def __init__(self, culture="european"):
        self.gear = gear_mats()
        self.dress = commando_mats()
        super().__init__(culture)

    def _torso(self, m):
        b, team, g, d = self.body, m["team"], self.gear, self.dress
        camo = d["camo"]
        cylinder(0.148, 0.2, (0, 0, 0.66), camo, verts=20, radius_top=0.13, parent=b)  # the smock's skirt
        cylinder(0.126, 0.34, (0, 0, 0.92), camo, verts=20, radius_top=0.114, parent=b)  # smock
        sphere(0.119, (0, 0, 1.055), camo, scale=(0.84, 1.42, 0.45), parent=b)  # shoulders
        ring(0.147, 0.008, (0, 0, 0.565), camo, parent=b)  # hem
        ring(0.128, 0.008, (0, 0, 0.8), g["webbing"], parent=b)  # drawn in at the waist
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        box((0.008, 0.012, 0.3), (0.122, 0, 0.95), g["sole"], rot=(0, -0.04, 0), parent=b, bevel=False)  # zip
        for side in (-1, 1):
            # Pockets: on the breast, slanted, and on the skirt.
            box((0.014, 0.06, 0.07), (0.118, 0.06 * side, 0.95), camo, rot=(0.12 * side, -0.08, 0), parent=b)
            a = 0.55 * side
            box((0.014, 0.07, 0.08), (0.146 * math.cos(a), 0.146 * math.sin(a), 0.64), camo, rot=(0, -0.1, a), parent=b)
            box((0.018, 0.074, 0.024), (0.148 * math.cos(a), 0.148 * math.sin(a), 0.685), camo, rot=(0, -0.1, a), parent=b)
        # The hood rolled into the collar, and a team scarf at the throat.
        sphere(0.07, (-0.05, 0, 1.12), camo, scale=(0.8, 1.3, 0.5), parent=b)
        ring(0.045, 0.016, (0, 0, 1.118), team, parent=b)
        sphere(0.02, (0.046, -0.01, 1.1), team, parent=b)
        box((0.012, 0.05, 0.06), (0.1, 0.0, 1.055), team, rot=(math.pi / 4, -0.25, 0), parent=b)
        # A belt with a pouch either side.
        cylinder(0.132, 0.036, (0, 0, 0.75), g["webbing"], verts=20, parent=b)
        for side in (-1, 1):
            a = 1.2 * side
            box((0.05, 0.06, 0.07), (0.14 * math.cos(a), 0.14 * math.sin(a), 0.73), g["webbing"], rot=(0, 0, a), parent=b)
        # The radio pack on its frame, the aerial, and the straps over the
        # shoulders to the belt.
        box((0.1, 0.2, 0.25), (-0.19, 0, 0.93), d["radio"], parent=b)
        box((0.11, 0.21, 0.03), (-0.19, 0, 1.065), g["sole"], parent=b)  # the panel on top
        for y, r in ((-0.05, 0.012), (0.0, 0.01), (0.04, 0.014)):
            cylinder(r, 0.02, (-0.17, y, 1.088), g["badge"] if r < 0.011 else g["sole"], verts=10, parent=b)
        box((0.012, 0.16, 0.18), (-0.244, 0, 0.92), g["webbing"], parent=b)  # a pocket on its back
        aerial = MeshBuilder("aerial")
        aerial.tube([(-0.2, 0.075, 1.08), (-0.225, 0.08, 1.3), (-0.26, 0.085, 1.55)], 0.006, g["sole"], sides=5, radius_end=0.0035)
        aerial.finish(parent=b)
        sphere(0.008, (-0.26, 0.085, 1.555), g["sole"], subdiv=1, parent=b)
        for side in (-1, 1):
            y = 0.078 * side
            pts = [(-0.14, y, 1.04), (-0.08, y, 1.1), (0.0, y, 1.115), (0.09, y, 1.085), (0.128, y, 1.0), (0.136, y, 0.86), (0.135, y * 1.1, 0.76)]
            _band("pack_strap", pts, [(p[0], 0, max(0.0, p[2] - 0.98)) for p in pts], 0.038, 0.01, g["webbing"], b)
        # The handset clipped high on the left strap, its cord coiling back.
        box((0.03, 0.036, 0.085), (0.148, 0.088, 1.0), g["sole"], rot=(0, -0.2, 0), parent=b)
        cord = MeshBuilder("cord")
        cord.tube([(0.14, 0.11, 0.96), (0.13, 0.15, 0.92), (0.06, 0.16, 0.9), (-0.05, 0.16, 0.94), (-0.14, 0.11, 1.0)], 0.005, g["sole"], sides=5)
        cord.finish(parent=b)
        # The submachine gun, slung across the chest: the stock end high on
        # the right, the muzzle hanging down to the left hip.
        self.gun = empty("smg", (0.17, -0.075, 0.99), parent=b)
        self.gun.rotation_euler = _along((0.05, 0.4, -0.86))
        self.gun.rotation_euler.x = -1.45  # its side to the chest, the magazine out to the right
        smg(g, self.gun)
        sling = MeshBuilder("smg_sling")
        sling.tube([(0.165, -0.075, 0.99), (0.13, -0.1, 1.06), (0.06, -0.11, 1.105), (-0.06, -0.1, 1.105)], 0.006, g["webbing"], sides=4)
        sling.tube([(0.17, 0.08, 0.66), (0.13, 0.13, 0.7), (0.06, 0.15, 0.74)], 0.006, g["webbing"], sides=4)
        sling.finish(parent=b)

    def _hat(self, m):
        # A beret: a snug band of the cloth round the head, its edge rolled,
        # and a soft crown pulled down to the right, with a badge over the
        # left eye.
        b, h, d, g = self.body, self.HEAD, self.dress, self.gear
        tilt = (0.1, 0.05, 0)  # lower over the right ear
        band = cylinder(0.094, 0.044, (-0.012, 0, h + 0.054), m["team"], verts=28, radius_top=0.09, parent=b)
        band.scale = (1.07, 0.98, 1.0)
        band.rotation_euler = tilt
        edge = ring(0.095, 0.0055, (-0.012, 0, h + 0.033), m["team"], segments=28, parent=b)  # its rolled edge
        edge.scale = (1.07, 0.98, 1.0)
        edge.rotation_euler = tilt
        crown = sphere(0.104, (-0.008, -0.03, h + 0.078), m["team"], scale=(1.0, 1.08, 0.3), subdiv=3, parent=b)
        crown.rotation_euler = (0.34, -0.04, 0)
        sphere(0.05, (-0.01, -0.084, h + 0.042), m["team"], scale=(1.3, 0.5, 0.6), parent=b)  # drooping over the right ear
        sphere(0.007, (-0.016, -0.03, h + 0.11), m["team"], subdiv=1, parent=b)  # the tab on top
        badge = cylinder(0.016, 0.006, (0.096, 0.032, h + 0.062), g["badge"], verts=12, rot=(0, math.pi / 2 - 0.2, 0), parent=b)
        badge.scale = (1.0, 0.85, 1.0)
        sphere(0.007, (0.1, 0.032, h + 0.062), g["brass"], scale=(0.6, 1, 1), subdiv=1, parent=b)

    def _arms(self, m):
        _arms_in(self, self.ELBOW, self.FOREARM - 0.005, self.dress["camo"], m["skin"], cuff=self.gear["webbing"])

    def _legs(self, m):
        g = self.gear
        models.Citizen._legs(self, {**m, "trousers": m["team"], "leather": g["boots"], "door": g["sole"]})
        for side, hip, knee in zip((-1, 1), self.legs, self.knees):
            box((0.075, 0.024, 0.085), (0.004, 0.058 * side, -0.19), m["team"], parent=hip)  # cargo pocket
            box((0.08, 0.028, 0.026), (0.004, 0.06 * side, -0.142), m["team"], parent=hip)
            ring(0.045, 0.009, (0, 0, -0.14), m["team"], parent=knee)  # bloused over the boot
        _boots(self, g)

    def _tool(self, m):
        self.tool = []


UNITS = {"infantry": Rifleman, "archer": MachineGunner, "scout": Commando}
