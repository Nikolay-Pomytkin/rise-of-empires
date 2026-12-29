"""The Industrial era's citizen (about 1880), one look for every culture:
see industrial.py and render_all.py, "Eras". `render_all` renders `Citizen`
as `citizen_industrial`, with every citizen animation, and every culture's
citizens wear it in the era.

A worker: a tweed flat cap, a waistcoat in the team colour over a
collarless shirt with its sleeves rolled above the elbow, a knotted
neckerchief, dark work trousers and boots. The rig, its animations (by the
same names, loop lengths and footing) and the boat are the plain
citizen's; the work is done with the period's tools:

- `chop`: a steel bow saw, pushed and pulled through a trunk at knee
  height, sawdust falling from the cut;
- `mine`: single-jacking, kneeling: a short sledge brought down on a drill
  steel held in the left hand, rock chips flying from the hole;
- `service`: working a handwheel on the well's riser;
- `sow`: a seed fiddle slung at the belly, its bow drawn back and forth to
  spin the spreader, seed flying out in a fan;
- `reap`: the scythe, with a cradle of wooden fingers over the blade;
- `saw`: the plank on two low sawhorses instead of blocks;
- `hammer`: a claw hammer with a steel head.
"""

import math
import random

import bpy
from mathutils import Vector

from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere
from oil_service import OilWorker


def mats():
    """The worker's clothes, under names of their own (`kit.paint` keeps one
    material per name)."""
    return {
        "shirt": paint("indcit_shirt", (0.88, 0.85, 0.78), (0.72, 0.68, 0.6), scale=10),
        "roll": paint("indcit_shirt_roll", (0.8, 0.77, 0.69), (0.64, 0.6, 0.52), scale=10),
        "trousers": paint("indcit_trousers", (0.24, 0.21, 0.18), (0.14, 0.12, 0.1), scale=9),
        "boots": paint("indcit_boots", (0.15, 0.11, 0.08), (0.08, 0.06, 0.04), scale=8, roughness=0.55),
        "cap": paint("indcit_tweed_cap", (0.32, 0.3, 0.27), (0.19, 0.18, 0.16), scale=26),
        "kerchief": paint("indcit_kerchief", (0.6, 0.2, 0.15), (0.42, 0.12, 0.09), scale=8),
        "brass": paint("indcit_brass", (0.72, 0.56, 0.28), (0.5, 0.37, 0.15), roughness=0.4, metallic=0.6),
    }


def tool_mats():
    """The worker's tools."""
    return {
        "steel": paint("indcit_steel", (0.72, 0.74, 0.77), (0.5, 0.52, 0.56), roughness=0.3, metallic=0.7),
        "dark_steel": paint("indcit_dark_steel", (0.3, 0.31, 0.34), (0.18, 0.19, 0.21), roughness=0.4, metallic=0.6),
        "blade": paint("indcit_saw_blade", (0.82, 0.84, 0.86), (0.62, 0.64, 0.67), roughness=0.25, metallic=0.75),
        "ash": paint("indcit_ash", (0.66, 0.5, 0.31), (0.48, 0.34, 0.19), scale=14),
        "fiddle": paint("indcit_fiddle_wood", (0.52, 0.34, 0.2), (0.36, 0.22, 0.12), scale=12),
        "sack": paint("indcit_seed_sack", (0.78, 0.7, 0.5), (0.6, 0.52, 0.34), scale=12),
        "seed": paint("indcit_seed", (0.92, 0.8, 0.45), (0.74, 0.6, 0.28), scale=12),
        "thong": paint("indcit_thong", (0.36, 0.22, 0.12), (0.22, 0.13, 0.07), scale=10),
        "sawdust": paint("indcit_sawdust", (0.99, 0.9, 0.66), (0.88, 0.74, 0.48), scale=20, roughness=0.95),
        "sawdust_heap": paint("indcit_sawdust_heap", (0.74, 0.6, 0.38), (0.58, 0.45, 0.26), scale=24, roughness=1.0),
        "chip": paint("indcit_rock_chip", (0.64, 0.61, 0.56), (0.45, 0.43, 0.39), scale=10),
        "rock_dust": paint("indcit_rock_dust", (0.5, 0.48, 0.45), (0.36, 0.34, 0.32), scale=16, roughness=1.0),
        "cradle": paint("indcit_cradle_wood", (0.74, 0.62, 0.42), (0.56, 0.45, 0.28), scale=14),
        "timber": paint("indcit_sawhorse", (0.46, 0.32, 0.19), (0.3, 0.2, 0.11), scale=10),
    }


def _drop(parts):
    """Delete these objects and everything parented to them."""
    doomed = []
    for part in parts:
        for o in (part, *part.children_recursive):
            if all(o is not d for d in doomed):
                doomed.append(o)
    for o in doomed:
        bpy.data.objects.remove(o, do_unlink=True)


def _heap(mat, x, y, rng, parent):
    """A small, uneven heap on the ground (sawdust, rock dust)."""
    return [
        sphere(rng.uniform(0.022, 0.034), (x + rng.uniform(-0.04, 0.04), y + rng.uniform(-0.04, 0.04), 0.0), mat, scale=(1.4, 1.1, rng.uniform(0.3, 0.45)), parent=parent)
        for _ in range(4)
    ]


def _lerp(a, b, k):
    return a + (b - a) * k


class Citizen(OilWorker):
    """`models.Citizen`, always on its European branch, dressed as a worker
    of about 1880."""

    def __init__(self, culture="european"):
        self.dress = mats()
        super().__init__("european")

    def _torso(self, m):
        b, team, d = self.body, m["team"], self.dress
        # Trousers up to the waist, round the seat.
        cylinder(0.128, 0.18, (0, 0, 0.73), d["trousers"], verts=20, radius_top=0.122, parent=b)
        sphere(0.127, (0, 0, 0.665), d["trousers"], scale=(0.96, 1.0, 0.5), parent=b)
        # The shirt, its shoulders showing past the waistcoat's.
        cylinder(0.117, 0.3, (0, 0, 0.94), d["shirt"], verts=20, radius_top=0.11, parent=b)
        sphere(0.116, (0, 0, 1.055), d["shirt"], scale=(0.82, 1.42, 0.42), parent=b)
        # The waistcoat, over the shirt and the top of the trousers, open in
        # a V at the neck.
        cylinder(0.125, 0.29, (0, 0, 0.925), team, verts=20, radius_top=0.116, parent=b)
        sphere(0.118, (0, 0, 1.055), team, scale=(0.85, 1.17, 0.45), parent=b)
        cylinder(0.062, 0.022, (0.112, 0.0, 1.06), d["shirt"], verts=3, rot=(0, 1.5708, 0), parent=b)  # the shirt in the V
        for z in (0.82, 0.87, 0.92, 0.97):  # buttons
            sphere(0.008, (0.125 - (z - 0.78) * 0.032, 0.0, z), d["brass"], subdiv=1, parent=b)
        # A watch chain from a buttonhole, hanging in a loop to the pocket.
        chain = MeshBuilder("watch_chain")
        chain.tube([(0.123, 0.0, 0.92), (0.127, 0.022, 0.895), (0.126, 0.045, 0.885), (0.121, 0.068, 0.895)], 0.0035, d["brass"], sides=5)
        chain.finish(parent=b)
        # Neck, and a neckerchief knotted at the throat.
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)
        ring(0.043, 0.014, (0, 0, 1.118), d["kerchief"], parent=b)
        sphere(0.017, (0.044, -0.012, 1.104), d["kerchief"], parent=b)
        for dy, tilt in ((-0.02, 0.35), (-0.004, -0.15)):
            box((0.01, 0.022, 0.052), (0.05, dy, 1.072), d["kerchief"], rot=(tilt, -0.25, 0), parent=b)

    def _hat(self, m):
        # A flat cap: a soft crown pulled forward over a short stiff peak.
        b, h, d = self.body, self.HEAD, self.dress
        cylinder(0.097, 0.032, (-0.01, 0, h + 0.035), d["cap"], verts=24, parent=b)  # round the head
        crown = sphere(0.1, (0.004, 0, h + 0.07), d["cap"], scale=(1.14, 1.04, 0.42), parent=b)
        crown.rotation_euler = (0, 0.14, 0)  # tipped forward over the brow
        sphere(0.011, (-0.004, 0, h + 0.112), d["cap"], scale=(1, 1, 0.6), subdiv=1, parent=b)  # button on top
        peak = MeshBuilder("cap_peak")
        peak.loft(
            [
                [(0.07, -0.082, h + 0.03), (0.07, 0.082, h + 0.03), (0.07, 0.082, h + 0.04), (0.07, -0.082, h + 0.04)],
                [(0.12, -0.07, h + 0.02), (0.12, 0.07, h + 0.02), (0.12, 0.07, h + 0.028), (0.12, -0.07, h + 0.028)],
                [(0.145, -0.04, h + 0.012), (0.145, 0.04, h + 0.012), (0.145, 0.04, h + 0.019), (0.145, -0.04, h + 0.019)],
            ],
            d["cap"],
            smooth=True,
        )
        peak.finish(parent=b)

    def _legs(self, m):
        super()._legs({**m, "trousers": self.dress["trousers"], "leather": self.dress["boots"]})

    def _arms(self, m):
        # The plain citizen's arms, with the shirt's sleeves rolled up above
        # the elbow, the forearms bare.
        d, skin = self.dress, m["skin"]
        self.arms, self.elbows = [], []
        for side in (-1, 1):
            p = empty(f"shoulder{side}", (0, self.SHOULDER_Y * side, self.SHOULDER_Z), parent=self.body)
            e = empty(f"elbow{side}", (0, 0, -self.ELBOW), parent=p)
            cylinder(0.037, 0.19, (0, 0, -0.09), d["shirt"], verts=12, radius_top=0.042, parent=p)  # sleeve
            ring(0.036, 0.014, (0, 0, -0.188), d["roll"], parent=p)  # rolled up
            cylinder(0.03, 0.07, (0, 0, -0.225), skin, verts=12, parent=p)  # bare above the elbow
            sphere(0.031, (0, 0, 0), skin, parent=e)  # elbow
            cylinder(0.026, 0.23, (0, 0, -0.11), skin, verts=12, radius_top=0.031, parent=e)  # forearm
            sphere(0.032, (0.003, 0, -0.25), skin, scale=(0.75, 0.55, 1.3), parent=e)  # hand
            sphere(0.013, (0.024, -0.01 * side, -0.233), skin, scale=(1.0, 1.0, 1.3), parent=e)  # thumb
            self.arms.append(p)
            self.elbows.append(e)

    # Tools ---------------------------------------------------------------------
    #
    # The plain citizen builds its kits (`models.Citizen._kits`); this one
    # takes away the axe, the pickaxe and the seed bag and puts the period's
    # tools in their place, each in the citizen's own frame like the plain
    # ones, the hands following them (`_work_arm`).

    # The bow saw: where its heel (the handle's end of the frame) is
    # mid-stroke and its heading, half the stroke, the hip height, the
    # feet, and where the hands hold it (in the saw's frame).
    BOWSAW_AT = (0.21, -0.16, 0.52)
    BOWSAW_YAW = 0.32
    BOWSAW_STROKE = 0.1
    BOWSAW_HIP = 0.5
    BOWSAW_FEET = (-0.14, 0.2)
    BOWSAW_GRIP = (-0.055, 0.0, 0.0)
    # Single-jacking: where the drill steel stands in the rock, its tilt
    # back toward the miner and its length, where the left hand holds it,
    # the sledge's heading as it strikes, and the right hand and the sledge
    # raised (grip, pitch) with the lean.
    STEEL_FOOT = (0.485, 0.01, 0.0)
    STEEL_TILT = 0.12
    STEEL_LENGTH = 0.42
    STEEL_HOLD = 0.33
    JACK_YAW = 0.75
    JACK_UP = ((0.265, -0.3, 0.96), -2.0, 0.5)
    JACK_LEAN = 0.55
    # The seed fiddle, in the body's frame: the box at the belly, the
    # spindle the bow's thong turns (and the spreader under it), half the
    # bow's stroke, and where the left hand steadies the box.
    FIDDLE_BOX = (0.175, 0.02, 0.83)
    FIDDLE_SPINDLE = (0.235, 0.02, 0.745)
    FIDDLE_DISC = 0.7
    FIDDLE_STROKE = 0.11
    FIDDLE_HOLD = (0.2, 0.1, 0.88)
    FIDDLE_HANDLE = (0.035, -0.33, 0.0)  # on the bow
    FIDDLE_BODY = (0.645, 0.08)  # hip, lean

    def _work_kits(self, m, dust):
        super()._work_kits(m, dust)
        t = self.tools = tool_mats()
        for name in ("chop", "mine", "sow"):
            _drop(self.kits.pop(name))
        rng = random.Random(41)
        self._bowsaw_kit(t, rng)
        self._jack_kit(t, rng)
        self._fiddle_kit(t, rng)
        self._cradle(t)
        self._claw(t)
        self._sawhorses(t)

    def _bowsaw_kit(self, t, rng):
        # A steel bow sprung over a thin blade, the frame arching to the
        # left, a wooden grip at the heel; a little heap of sawdust under
        # the cut, and sawdust falling from it.
        root = self.root
        self.bowsaw = empty("bow_saw", parent=root)
        length, depth = 0.72, 0.16
        box((length - 0.03, 0.026, 0.004), (length / 2, -0.004, 0.0), t["blade"], parent=self.bowsaw, bevel=False)
        bow = MeshBuilder("bow_saw_frame")
        rail = [Vector((length * u, depth * math.sin(math.pi * u) ** 0.6, 0.0)) for u in (i / 14 for i in range(15))]
        bow.tube(rail, 0.0085, t["dark_steel"], sides=8)
        self.bowsaw_hold = rail[4]
        self.bowsaw_tangent = (rail[5] - rail[3]).normalized()
        bow.finish(parent=self.bowsaw)
        for x in (0.0, length):
            cylinder(0.012, 0.02, (x, 0, 0), t["steel"], verts=8, parent=self.bowsaw)  # the blade's pins
        cylinder(0.016, 0.11, (-0.05, 0, 0), t["ash"], verts=10, rot=(0, math.pi / 2, 0), parent=self.bowsaw)  # grip
        along = Vector((math.cos(self.BOWSAW_YAW), math.sin(self.BOWSAW_YAW), 0.0))
        kerf = Vector(self.BOWSAW_AT) + along * 0.56
        chop = [self.bowsaw, *_heap(t["sawdust_heap"], kerf.x, kerf.y, rng, root)]
        self.bowsaw_dust = []
        for i in range(12):
            start = kerf + along * rng.uniform(-0.07, 0.07) + Vector((0, rng.uniform(-0.02, 0.02), -0.01))
            velocity = Vector((rng.uniform(-0.15, 0.15), rng.uniform(-0.2, 0.2), rng.uniform(0.0, 0.2)))
            speck = sphere(rng.uniform(0.012, 0.018), (0, 0, 0), t["sawdust"], subdiv=1, parent=root)
            chop.append(speck)
            self.bowsaw_dust.append((speck, start, velocity, i / 12, 0.45, 6.0))
        self.kits["chop"] = chop

    def _jack_kit(self, t, rng):
        # A drill steel standing in its hole, a short sledge (a single
        # jack), a ring of rock dust round the hole and chips thrown out of
        # it at each blow.
        root = self.root
        foot = Vector(self.STEEL_FOOT)
        axis = Vector((-math.sin(self.STEEL_TILT), 0.0, math.cos(self.STEEL_TILT)))
        top = foot + axis * self.STEEL_LENGTH
        steel = empty("drill_steel", foot, parent=root)
        steel.rotation_euler = (0, -self.STEEL_TILT, 0)
        cylinder(0.011, self.STEEL_LENGTH, (0, 0, self.STEEL_LENGTH / 2), t["dark_steel"], verts=8, parent=steel)
        cylinder(0.016, 0.022, (0, 0, self.STEEL_LENGTH - 0.01), t["steel"], verts=10, parent=steel)  # its battered head
        self.jack = empty("single_jack", parent=root)
        cylinder(0.014, 0.31, (0.155, 0, 0), t["ash"], verts=8, rot=(0, math.pi / 2, 0), parent=self.jack)
        box((0.06, 0.056, 0.12), (0.33, 0, 0), t["steel"], parent=self.jack)
        for z in (-0.06, 0.06):
            cylinder(0.027, 0.014, (0.33, 0, z), t["steel"], verts=12, parent=self.jack)  # its faces
        mine = [steel, self.jack, *_heap(t["rock_dust"], foot.x, foot.y, rng, root)]
        # The blow: the sledge's head on the steel, its handle level.
        head = top + Vector((0, 0, 0.067))
        heading = Vector((math.cos(self.JACK_YAW), math.sin(self.JACK_YAW), 0.0))
        grip = head - heading * 0.33
        self.jack_hit = (grip, 0.0, self.JACK_LEAN)
        self.jack_bounce = (grip + Vector((0.0, -0.012, 0.027)), -0.15, self.JACK_LEAN)
        self.jack_up = (Vector(self.JACK_UP[0]), self.JACK_UP[1], self.JACK_UP[2])
        self.steel_axis = axis
        self.steel_hold = foot + axis * (self.STEEL_HOLD / axis.z)
        self.jack_specks = []
        hole = foot + Vector((0, 0, 0.02))
        for i in range(9):
            a = rng.uniform(0, 2 * math.pi)
            velocity = Vector((0.5 * math.cos(a), 0.5 * math.sin(a), rng.uniform(0.7, 1.3)))
            speck = sphere(rng.uniform(0.014, 0.024), (0, 0, 0), t["chip"], subdiv=1, parent=root)
            speck.scale = (1.0, 0.8, 0.7)
            mine.append(speck)
            self.jack_specks.append((speck, hole, velocity, rng.uniform(0.0, 0.02), 0.32, 8.0))
        self.kits["mine"] = mine

    def _fiddle_kit(self, t, rng):
        # The seed fiddle, slung at the belly on a strap over the left
        # shoulder: a wooden box with the seed sack on it, a spindle in
        # front turning a spreader under it, and the bow whose thong is
        # wound round the spindle.
        b = self.body
        fiddle = empty("seed_fiddle", parent=b)
        c = Vector(self.FIDDLE_BOX)
        box((0.1, 0.16, 0.1), c, t["fiddle"], parent=fiddle)
        sphere(0.075, c + Vector((0.0, 0.0, 0.07)), t["sack"], scale=(0.75, 1.05, 0.72), parent=fiddle)
        ring(0.03, 0.008, c + Vector((0.0, 0.0, 0.125)), t["thong"], parent=fiddle, segments=12)  # its neck tied
        sx, sy, _ = self.FIDDLE_SPINDLE
        self.fiddle_spin = empty("spreader", (sx, sy, self.FIDDLE_DISC), parent=fiddle)
        cylinder(0.007, 0.09, (0, 0, 0.045), t["steel"], verts=6, parent=self.fiddle_spin)
        cylinder(0.065, 0.008, (0, 0, 0), t["dark_steel"], verts=20, parent=self.fiddle_spin)
        for i in range(4):
            a = i * math.pi / 2
            box((0.056, 0.006, 0.016), (0.03 * math.cos(a), 0.03 * math.sin(a), 0.011), t["dark_steel"], rot=(0, 0, a), parent=self.fiddle_spin, bevel=False)
        strap = MeshBuilder("fiddle_strap")
        strap.tube(
            [(0.17, 0.1, 0.86), (0.13, 0.1, 0.95), (0.09, 0.105, 1.06), (0.0, 0.112, 1.1), (-0.1, 0.06, 1.01), (-0.128, -0.04, 0.88), (-0.08, -0.12, 0.84), (0.05, -0.135, 0.84), (0.15, -0.065, 0.84)],
            0.008,
            t["thong"],
            sides=5,
        )
        strap.finish(parent=fiddle)
        self.fiddle_bow = empty("fiddle_bow", self.FIDDLE_SPINDLE, parent=b)
        bow = MeshBuilder("fiddle_bow")
        bow.tube([(0.035, 0.14, 0.0), (0.045, -0.13, 0.008), (0.035, -0.3, 0.0)], 0.009, t["ash"], sides=6)
        bow.tube([(0.035, 0.14, 0.0), (0.0, 0.13, 0.0), (0.0, -0.29, 0.0), (0.035, -0.3, 0.0)], 0.0035, t["thong"], sides=4)
        bow.finish(parent=self.fiddle_bow)
        cylinder(0.014, 0.07, (0.035, -0.33, 0.0), t["ash"], verts=8, rot=(math.pi / 2, 0, 0), parent=self.fiddle_bow)  # handle
        # Seed flung off the spreader in a fan ahead, all through the loop.
        hip, lean = self.FIDDLE_BODY
        loc, turn = self._body_frame(hip, lean)
        disc = loc + turn @ Vector((sx, sy, self.FIDDLE_DISC))
        sow = [fiddle, self.fiddle_bow]
        self.fiddle_seeds = []
        for i in range(14):
            a = rng.uniform(-1.2, 1.2)
            out = Vector((math.cos(a), math.sin(a), 0.0))
            velocity = out * rng.uniform(0.8, 1.3) + Vector((0, 0, rng.uniform(0.25, 0.45)))
            speck = sphere(rng.uniform(0.012, 0.016), (0, 0, 0), t["seed"], subdiv=1, parent=self.root)
            sow.append(speck)
            self.fiddle_seeds.append((speck, disc + out * 0.065, velocity, i / 14, 0.55, 6.0))
        self.kits["sow"] = sow

    def _cradle(self, t):
        # Grain fingers over the scythe's blade, on a post above its heel,
        # braced to the snath, so the mown stalks fall in a laid swath.
        heel = Vector(self.REAP_HEEL)
        blade = [Vector(p) for p in ((0.02, 0.0, 0.0), (0.11, 0.2, -0.01), (0.12, 0.4, -0.015), (0.07, 0.54, -0.015))]
        cradle = MeshBuilder("cradle")
        cradle.tube([heel + Vector((-0.01, 0.0, 0.03)), heel + Vector((-0.03, 0.0, 0.23))], 0.012, t["cradle"], sides=6)
        for i, dz in enumerate((0.08, 0.14, 0.2)):
            shrink = 1.0 - 0.07 * i
            cradle.tube([heel + Vector((-0.02 + p.x * shrink, p.y * shrink, p.z + dz)) for p in blade], 0.007, t["cradle"], sides=5, radius_end=0.004)
        top = Vector(self.REAP_TOP)
        cradle.tube([heel + Vector((-0.03, 0.0, 0.22)), heel.lerp(top, 0.28) + Vector((0.0, 0.03, 0.0))], 0.007, t["cradle"], sides=5)
        cradle.finish(parent=self.scythe)

    def _claw(self, t):
        # The hammer's head in steel, with a claw curving back from it.
        for o in self.hammer.children:
            for slot in o.material_slots:
                if slot.material is not None and slot.material.name.startswith("cit_hammer_iron"):
                    slot.material = t["steel"]
        claw = MeshBuilder("claw")
        for y in (-0.009, 0.009):
            claw.tube([(0.2, y, 0.04), (0.198, y, 0.085), (0.176, y, 0.112), (0.15, y, 0.12)], 0.009, t["steel"], sides=6, radius_end=0.003)
        claw.finish(parent=self.hammer)

    def _sawhorses(self, t):
        # The plank laid across two low sawhorses instead of blocks.
        saw = self.kits["saw"]
        _drop(saw[:2])
        del saw[:2]
        kx = self.SAW_KERF[0]
        z = self.SAW_TOP - 0.05
        for y in (-0.06, 0.2):
            horse = MeshBuilder("sawhorse")
            horse.box((kx, y, z - 0.02), (0.22, 0.05, 0.04), t["timber"])
            for sx in (-1, 1):
                for sy in (-1, 1):
                    horse.tube([(kx + 0.075 * sx, y + 0.012 * sy, z - 0.03), (kx + 0.09 * sx, y + 0.075 * sy, 0.0)], 0.012, t["timber"], sides=6)
            saw.insert(0, horse.finish(parent=self.root))

    # Poses ---------------------------------------------------------------------

    def _chop(self, t):
        """The bow saw drawn back at the start of the loop, pushed through
        the trunk and drawn back, the body rocking into the push."""
        push = -math.cos(2 * math.pi * t)
        along = Vector((math.cos(self.BOWSAW_YAW), math.sin(self.BOWSAW_YAW), 0.0))
        self._stand(self.BOWSAW_HIP, 0.42 + 0.05 * push, 0.04 * push, feet=self.BOWSAW_FEET)
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, 0.29 - 0.05 * push, -0.04 * push)
        self.bowsaw.location = Vector(self.BOWSAW_AT) + along * (self.BOWSAW_STROKE * push)
        self.bowsaw.rotation_euler = (0, 0, self.BOWSAW_YAW)
        frame = self.bowsaw.matrix_basis
        self._work_arm(-1, frame @ Vector(self.BOWSAW_GRIP), along, (-0.35, -1, -0.4))
        self._work_arm(1, frame @ self.bowsaw_hold, frame.to_3x3() @ self.bowsaw_tangent)
        self._specks(t, self.bowsaw_dust)

    def _kneel(self, lean):
        """Down on the right knee, the left foot forward (as for `saw`)."""
        self._sit(self.SAW_HIP, lean)
        self.legs[0].rotation_euler = (0, 0.2, 0)
        self.knees[0].rotation_euler = (0, 1.47, 0)
        thigh, knee = self._leg_to(0.3, -self.SAW_HIP)
        self.legs[1].rotation_euler = (0, thigh, 0)
        self.knees[1].rotation_euler = (0, knee, 0)

    def _mine(self, t):
        """Single-jacking: the sledge lands on the drill steel, bounces, is
        raised over the shoulder and brought down hard, the left hand
        holding the steel in its hole."""
        a, b, k = self._swing(t, self.jack_hit, self.jack_bounce, self.jack_up, hold=0.52, strike=0.58, power=1.35)
        # Let the hand describe an arc forward and outside the right
        # shoulder. The rebound just lifts the head free of the steel.
        grip = a[0].lerp(b[0], k)
        if t >= 0.1:
            grip.x += 0.22 * math.sin(math.pi * k)
        pitch, lean = _lerp(a[1], b[1], k), _lerp(a[2], b[2], k)
        self._kneel(lean)
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, 1.16 - lean, 0.04)
        self.jack.location = grip
        self.jack.rotation_euler = (0, pitch, self.JACK_YAW)
        frame = self.jack.matrix_basis
        self._work_arm(-1, frame @ Vector((0.045, 0, 0)), frame.to_3x3().col[0], (-0.1, -1, 0))
        self._work_arm(1, self.steel_hold, self.steel_axis)
        self._specks(t, self.jack_specks)

    def _sow(self, t):
        """The fiddle's bow drawn out to the right and back in, the body
        turning a little with it, seed flying off the spreader."""
        c = math.cos(2 * math.pi * t)
        hip, lean = self.FIDDLE_BODY
        self._stand(hip + 0.006 * math.cos(4 * math.pi * t), lean, -0.05 * c, feet=(-0.06, 0.12))
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, 0.16, 0.05 * c)
        dy = self.FIDDLE_STROKE * c
        sx, sy, sz = self.FIDDLE_SPINDLE
        self.fiddle_bow.location = (sx, sy + dy, sz)
        self.fiddle_spin.rotation_euler = (0, 0, 30.0 * dy)
        body = self.body.matrix_basis
        self._work_arm(-1, body @ (self.fiddle_bow.matrix_basis @ Vector(self.FIDDLE_HANDLE)), body.to_3x3().col[1])
        self._work_arm(1, body @ Vector(self.FIDDLE_HOLD))
        self._specks(t, self.fiddle_seeds)
