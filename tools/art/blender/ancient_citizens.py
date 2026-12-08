"""Antiquity's citizens (the Ancient and Classical Ages), one look per
culture: see render_all.py, "Eras". `render_all` renders `Citizen` as
`citizen_ancient`, `Citizen_mediterranean` as
`citizen_mediterranean_ancient` and `Citizen_asian` as
`citizen_asian_ancient`, with every citizen animation.

Each is `models.Citizen` of its culture (the rig, the animations by name,
loop length and footing, the builder's saw and hammer and the boat), in
the period's dress, the tunic or robe in the team colour as the plain
citizen's is:

- European (the northern Iron Age): a belted wool tunic over checked
  trousers bound at the shin, soft leather shoes, a short dark cloak over
  the back pinned at the right shoulder with a bronze ring brooch, a
  bronze torc, long fair hair tied back in a braid and a drooping
  moustache, bare-headed; a sickle hangs at the belt.
- Mediterranean (Greeks and Romans): a short tunic belted with a cord and
  bloused over it, a dark stripe down each side from the shoulder, bare
  knees, sandals strapped up the calf and a broad felt sun hat (a
  petasos) on a chin cord.
- Asian (early imperial China): a knee-length robe crossed at the chest
  with a broad dark collar band, wide sleeves edged dark, a black sash
  with hanging ends, loose hemp trousers, straw sandals and the hair in a
  topknot wrapped in black cloth with a hairpin; seed is sown from a
  woven basket.

Every culture's tools are hand-forged dark iron.
"""

import math

import bpy

import models
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere


def mats():
    """Clothes and tools, under names of their own (`kit.paint` keeps one
    material per name)."""
    return {
        # European
        "fair_hair": paint("anc_cit_fair_hair", (0.5, 0.25, 0.1), (0.34, 0.15, 0.06), scale=18),
        "cloak": paint("anc_cit_cloak", (0.15, 0.1, 0.065), (0.08, 0.055, 0.035), scale=22),
        "cloak_edge": paint("anc_cit_cloak_edge", (0.5, 0.42, 0.24), (0.36, 0.29, 0.15), scale=10),
        "check": paint("anc_cit_check", (0.4, 0.36, 0.2), (0.24, 0.22, 0.12), scale=60),
        "binding": paint("anc_cit_binding", (0.3, 0.2, 0.12), (0.18, 0.12, 0.07), scale=8),
        "shoe": paint("anc_cit_shoe", (0.34, 0.22, 0.13), (0.22, 0.14, 0.08), scale=8, roughness=0.6),
        "bronze": paint("anc_cit_bronze", (0.78, 0.56, 0.26), (0.52, 0.34, 0.14), roughness=0.35, metallic=0.75),
        # Mediterranean
        "felt": paint("anc_cit_felt", (0.56, 0.42, 0.26), (0.4, 0.29, 0.17), scale=14),
        "felt_dark": paint("anc_cit_felt_dark", (0.36, 0.25, 0.15), (0.24, 0.16, 0.09), scale=10),
        "cord": paint("anc_cit_cord", (0.84, 0.76, 0.56), (0.64, 0.56, 0.38), scale=12),
        "stripe": paint("anc_cit_clavus", (0.42, 0.12, 0.1), (0.28, 0.07, 0.06), scale=8),
        "sandal": paint("anc_cit_sandal", (0.46, 0.3, 0.16), (0.3, 0.19, 0.1), scale=8, roughness=0.6),
        "dark_hair": paint("anc_cit_dark_hair", (0.2, 0.14, 0.1), (0.11, 0.08, 0.05), scale=18),
        # Asian
        "black": paint("anc_cit_black_silk", (0.08, 0.08, 0.09), (0.04, 0.04, 0.05), scale=8, roughness=0.6),
        "collar_band": paint("anc_cit_collar_band", (0.13, 0.11, 0.12), (0.07, 0.06, 0.07), scale=8),
        "inner": paint("anc_cit_inner_collar", (0.9, 0.87, 0.78), (0.76, 0.72, 0.62), scale=8),
        "hemp": paint("anc_cit_hemp", (0.72, 0.66, 0.52), (0.54, 0.48, 0.36), scale=16),
        "straw": paint("anc_cit_straw", (0.78, 0.66, 0.4), (0.58, 0.46, 0.24), scale=20),
        "basket": paint("anc_cit_basket", (0.64, 0.5, 0.28), (0.44, 0.33, 0.16), scale=34),
        "pin": paint("anc_cit_hairpin", (0.5, 0.32, 0.18), (0.34, 0.2, 0.1), scale=8),
        "black_hair": paint("anc_cit_black_hair", (0.09, 0.08, 0.08), (0.04, 0.04, 0.04), scale=18),
        # Tools
        "iron": paint("anc_cit_iron", (0.34, 0.33, 0.33), (0.2, 0.19, 0.19), scale=14, roughness=0.55, metallic=0.55),
        "edge": paint("anc_cit_iron_edge", (0.62, 0.62, 0.62), (0.46, 0.46, 0.46), roughness=0.4, metallic=0.6),
    }


# The plain citizen's tool metals, by material name, and what each becomes.
_IRON = {"cit_steel": "iron", "cit_pick_iron": "iron", "cit_hammer_iron": "iron", "cit_edge": "edge", "cit_saw_steel": "edge"}


def _arc(rx, ry, z, a0, a1, n, x0=0.0):
    """Points on an ellipse round the body at height `z`, from angle `a0`
    to `a1` (radians, 0 ahead)."""
    pts = []
    for i in range(n):
        a = a0 + (a1 - a0) * i / (n - 1)
        pts.append((x0 + rx * math.cos(a), ry * math.sin(a), z))
    return pts


def _shell(name, sections, thickness, mat, parent, n=13):
    """A curved sheet of cloth: each section (rx, ry, z, a0, a1, x0) an arc,
    the sheet `thickness` thick inward."""
    mb = MeshBuilder(name)
    loops = []
    for rx, ry, z, a0, a1, x0 in sections:
        outer = _arc(rx, ry, z, a0, a1, n, x0)
        inner = _arc(rx - thickness, ry - thickness, z, a0, a1, n, x0)
        loops.append(outer + list(reversed(inner)))
    mb.loft(loops, mat, smooth=True)
    return mb.finish(parent=parent)


def _drop(parts):
    """Delete these objects and everything parented to them."""
    doomed = []
    for part in parts:
        for o in (part, *part.children_recursive):
            if all(o is not d for d in doomed):
                doomed.append(o)
    for o in doomed:
        bpy.data.objects.remove(o, do_unlink=True)


class _Ancient(models.Citizen):
    """`models.Citizen` of a culture, in Antiquity's dress; its tools in
    dark iron."""

    CULTURE = "european"

    def __init__(self, culture=None):
        self.dress = mats()
        super().__init__(self.CULTURE)

    def _work_kits(self, m, dust):
        super()._work_kits(m, dust)
        for tool in (self.axe, self.pick, self.scythe, self.hammer, self.saw):
            for o in (tool, *tool.children_recursive):
                for slot in getattr(o, "material_slots", ()):
                    if slot.material is not None and slot.material.name in _IRON:
                        slot.material = self.dress[_IRON[slot.material.name]]

    def _neck(self, m):
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=self.body)

    def _limb_pivots(self, side, legs):
        """A hip and knee (or shoulder and elbow) pivot on `side`."""
        if legs:
            p = empty(f"hip{side}", (0, 0.062 * side, self.HIP_Z), parent=self.root)
            return p, empty(f"knee{side}", (0, 0, -self.KNEE), parent=p)
        p = empty(f"shoulder{side}", (0, self.SHOULDER_Y * side, self.SHOULDER_Z), parent=self.body)
        return p, empty(f"elbow{side}", (0, 0, -self.ELBOW), parent=p)

    def _hand(self, e, side, skin):
        E = self.ELBOW
        sphere(0.032, (0.003, 0, E - 0.505), skin, scale=(0.75, 0.55, 1.3), parent=e)
        sphere(0.013, (0.024, -0.01 * side, E - 0.488), skin, scale=(1.0, 1.0, 1.3), parent=e)


class Citizen(_Ancient):
    """The northern Iron Age: tunic, checked trousers, cloak and brooch."""

    CULTURE = "european"

    def _hair(self, m):
        return self.dress["fair_hair"]

    def _torso(self, m):
        b, team, d = self.body, m["team"], self.dress
        # The tunic, to mid-thigh, flaring a little below the belt.
        cylinder(0.148, 0.17, (0, 0, 0.665), team, verts=20, radius_top=0.122, parent=b)
        cylinder(0.122, 0.34, (0, 0, 0.91), team, verts=20, radius_top=0.112, parent=b)
        sphere(0.118, (0, 0, 1.055), team, scale=(0.82, 1.42, 0.42), parent=b)
        ring(0.147, 0.009, (0, 0, 0.585), d["cloak_edge"], parent=b)  # woven hem band
        self._neck(m)
        # A bronze torc round the neck, its two knobbed ends in front.
        ring(0.05, 0.011, (0.004, 0, 1.112), d["bronze"], parent=b)
        for side in (-1, 1):
            sphere(0.014, (0.05, 0.016 * side, 1.104), d["bronze"], subdiv=1, parent=b)
        # Leather belt, a bronze ring buckle, a pouch and a sickle at the
        # left hip.
        cylinder(0.126, 0.036, (0, 0, 0.8), m["leather"], verts=20, parent=b)
        ring(0.02, 0.006, (0.127, 0, 0.8), d["bronze"], rot=(0, math.pi / 2, 0), parent=b)
        box((0.058, 0.036, 0.066), (0.035, -0.135, 0.755), m["leather"], parent=b)
        sickle = MeshBuilder("sickle")
        sickle.tube([(0.02, 0.134, 0.81), (0.02, 0.135, 0.73)], 0.011, m["wood"], sides=6)
        sickle.tube(
            [(0.02, 0.136, 0.73), (0.07, 0.14, 0.7), (0.1, 0.14, 0.64), (0.07, 0.14, 0.58), (0.02, 0.137, 0.58)],
            0.008,
            d["iron"],
            sides=5,
            radius_end=0.003,
        )
        sickle.finish(parent=b)
        # The cloak: dark wool over the shoulders and down the back to the
        # shoulder blades, pinned at the right shoulder.
        top, low = (math.radians(70), math.radians(290)), (math.radians(100), math.radians(260))
        _shell(
            "cloak",
            [
                (0.07, 0.1, 1.135, *top, -0.01),
                (0.112, 0.19, 1.085, *top, -0.01),
                (0.13, 0.185, 1.0, *low, -0.02),
                (0.142, 0.175, 0.9, *low, -0.03),
            ],
            0.016,
            d["cloak"],
            b,
        )
        # The brooch: a bronze ring with a pin across it.
        ring(0.022, 0.006, (0.06, -0.12, 1.08), d["bronze"], rot=(0, 1.3, 0.6), parent=b)
        box((0.004, 0.05, 0.004), (0.065, -0.12, 1.08), d["bronze"], rot=(0.5, 0, 0.6), parent=b, bevel=False)

    def _head(self, m):
        super()._head(m)
        b, h, hair = self.body, self.HEAD, self.hair
        # Long hair to the shoulders behind, a braid down the back, and a
        # drooping moustache.
        sphere(0.07, (-0.06, 0, h - 0.07), hair, scale=(0.75, 1.2, 1.2), parent=b)
        braid = MeshBuilder("braid")
        braid.tube([(-0.1, 0.0, h - 0.06), (-0.13, 0.0, h - 0.16), (-0.135, 0.0, h - 0.25)], 0.018, hair, sides=6, radius_end=0.01)
        braid.finish(parent=b)
        ring(0.016, 0.005, (-0.13, 0, h - 0.2), self.dress["binding"], parent=b, segments=10)
        tash = MeshBuilder("moustache")
        for side in (-1, 1):
            tash.tube([(0.085, 0.0, h - 0.03), (0.084, 0.018 * side, h - 0.034), (0.076, 0.03 * side, h - 0.06)], 0.007, hair, sides=5, radius_end=0.004)
        tash.finish(parent=b)

    def _hat(self, m):
        # Bare-headed: the hair a little fuller on top.
        b, h = self.body, self.HEAD
        sphere(0.088, (-0.012, 0, h + 0.035), self.hair, scale=(1.05, 0.98, 0.66), parent=b)

    def _legs(self, m):
        d = self.dress
        self.legs, self.knees = [], []
        for side in (-1, 1):
            p, k = self._limb_pivots(side, True)
            K = self.KNEE
            cylinder(0.05, 0.31, (0, 0, -0.155), d["check"], verts=12, radius_top=0.057, parent=p)
            sphere(0.048, (0, 0, 0), d["check"], parent=k)
            cylinder(0.04, 0.29, (0, 0, K - 0.47), d["check"], verts=12, radius_top=0.047, parent=k)
            # Leather thongs bound crosswise round the shin.
            for i, z in enumerate((-0.58, -0.54, -0.5, -0.46, -0.42)):
                r = 0.041 + 0.008 * (z + 0.58) / 0.16
                ring(r, 0.006, (0, 0, K + z), d["binding"], rot=(0.22 * (1 if i % 2 else -1), 0, 0), parent=k)
            # Soft leather shoes, gathered at the ankle.
            box((0.13, 0.058, 0.042), (0.03, 0, K - 0.628), d["shoe"], parent=k)
            sphere(0.03, (0.088, 0, K - 0.632), d["shoe"], scale=(1.15, 1.0, 0.7), parent=k)
            cylinder(0.043, 0.04, (0, 0, K - 0.61), d["shoe"], verts=12, parent=k)
            box((0.15, 0.062, 0.01), (0.035, 0, K - 0.651), d["binding"], parent=k)
            self.legs.append(p)
            self.knees.append(k)

    def _arms(self, m):
        # Long sleeves to the wrist, with a woven cuff.
        team, skin, d = m["team"], m["skin"], self.dress
        self.arms, self.elbows = [], []
        E = self.ELBOW
        for side in (-1, 1):
            p, e = self._limb_pivots(side, False)
            cylinder(0.034, 0.26, (0, 0, -0.125), team, verts=12, radius_top=0.04, parent=p)
            sphere(0.034, (0, 0, 0), team, parent=e)
            cylinder(0.03, 0.2, (0, 0, E - 0.35), team, verts=12, radius_top=0.034, parent=e)
            ring(0.03, 0.008, (0, 0, E - 0.448), d["cloak_edge"], parent=e)
            self._hand(e, side, skin)
            self.arms.append(p)
            self.elbows.append(e)


class Citizen_mediterranean(_Ancient):
    """Greece and Rome: a short belted tunic, sandals and a petasos."""

    CULTURE = "mediterranean"

    def _hair(self, m):
        return self.dress["dark_hair"]

    def _torso(self, m):
        b, team, d = self.body, m["team"], self.dress
        # The tunic, to above the knee, bloused over a cord girdle.
        cylinder(0.15, 0.2, (0, 0, 0.655), team, verts=20, radius_top=0.124, parent=b)
        cylinder(0.122, 0.34, (0, 0, 0.91), team, verts=20, radius_top=0.112, parent=b)
        sphere(0.118, (0, 0, 1.055), team, scale=(0.82, 1.42, 0.42), parent=b)
        sphere(0.132, (0, 0, 0.83), team, scale=(1.0, 1.0, 0.36), parent=b)  # bloused over the girdle
        for i in range(12):
            a = (i + 0.5) * 2.0 * math.pi / 12
            cylinder(0.01, 0.13, (0.142 * math.cos(a), 0.142 * math.sin(a), 0.62), team, verts=8, radius_top=0.003, rot=(0, -0.2, a), parent=b)
        ring(0.15, 0.007, (0, 0, 0.558), d["stripe"], parent=b)  # hem
        # A dark stripe down each side, front and back, over the shoulder.
        for side in (-1, 1):
            for x, tilt in ((0.114, -0.03), (-0.114, 0.03)):
                box((0.006, 0.019, 0.42), (x, 0.062 * side, 0.83), d["stripe"], rot=(0, tilt, 0), parent=b, bevel=False)
            box((0.2, 0.019, 0.006), (0.0, 0.062 * side, 1.098), d["stripe"], parent=b, bevel=False)
        cylinder(0.124, 0.016, (0, 0, 0.805), d["cord"], verts=20, parent=b)  # girdle
        for dy, tilt in ((0.02, 0.2), (0.04, -0.1)):
            box((0.01, 0.01, 0.09), (0.125, dy, 0.76), d["cord"], rot=(tilt, 0, 0), parent=b)  # its knotted ends
        self._neck(m)
        ring(0.046, 0.012, (0, 0, 1.112), team, parent=b)  # the round neck

    def _hat(self, m):
        # Short dark hair under a petasos: a low felt crown on a broad,
        # slightly drooping brim, tied under the chin.
        b, h, d = self.body, self.HEAD, self.dress
        sphere(0.09, (-0.012, 0, h + 0.03), self.hair, scale=(1.04, 0.96, 0.62), parent=b)
        top = []
        for r, dz in ((0.085, 0.072), (0.15, 0.06), (0.205, 0.038), (0.218, 0.028)):
            top.append([(r * math.cos(a), r * math.sin(a), h + dz) for a in (i * 2 * math.pi / 28 for i in range(28))])
        under = [[(x, y, z - 0.012) for x, y, z in loop] for loop in reversed(top)]
        brim = MeshBuilder("petasos_brim")
        brim.loft(top + under + [top[0]], d["felt"], smooth=True, cap=False)
        brim.finish(parent=b)
        sphere(0.088, (0, 0, h + 0.075), d["felt"], scale=(1.0, 1.0, 0.62), parent=b)  # crown
        cylinder(0.09, 0.016, (0, 0, h + 0.07), d["felt_dark"], verts=20, parent=b)  # band
        cord = MeshBuilder("chin_cord")
        for side in (-1, 1):
            cord.tube([(0.0, 0.085 * side, h + 0.06), (0.01, 0.08 * side, h - 0.03), (0.045, 0.035 * side, h - 0.09), (0.05, 0.0, h - 0.1)], 0.004, d["felt_dark"], sides=4)
        cord.finish(parent=b)

    def _legs(self, m):
        d, skin = self.dress, m["skin"]
        self.legs, self.knees = [], []
        K = self.KNEE
        for side in (-1, 1):
            p, k = self._limb_pivots(side, True)
            cylinder(0.044, 0.31, (0, 0, -0.155), skin, verts=12, radius_top=0.054, parent=p)
            sphere(0.042, (0, 0, 0), skin, parent=k)
            cylinder(0.032, 0.3, (0, 0, K - 0.46), skin, verts=12, radius_top=0.042, parent=k)
            box((0.15, 0.064, 0.016), (0.03, 0, K - 0.652), d["sandal"], parent=k)  # sole
            box((0.1, 0.05, 0.034), (0.025, 0, K - 0.627), skin, parent=k)
            sphere(0.026, (0.078, 0, K - 0.629), skin, scale=(1.0, 1.0, 0.65), parent=k)
            box((0.016, 0.056, 0.02), (0.06, 0, K - 0.624), d["sandal"], parent=k)
            box((0.016, 0.056, 0.02), (0.02, 0, K - 0.616), d["sandal"], parent=k)
            # Straps crossed up the calf to below the knee.
            for i, z in enumerate((-0.6, -0.55, -0.5, -0.45, -0.4, -0.35)):
                r = 0.033 + 0.009 * (z + 0.62) / 0.27
                ring(r, 0.006, (0, 0, K + z), d["sandal"], rot=(0.3 * (1 if i % 2 else -1), 0, 0), parent=k)
            self.legs.append(p)
            self.knees.append(k)

    def _arms(self, m):
        # Short sleeves cut in one with the tunic, over bare arms.
        team, skin = m["team"], m["skin"]
        self.arms, self.elbows = [], []
        E = self.ELBOW
        for side in (-1, 1):
            p, e = self._limb_pivots(side, False)
            cylinder(0.043, 0.12, (0, 0, -0.045), team, verts=12, radius_top=0.042, parent=p)
            cylinder(0.031, 0.17, (0, 0, -0.17), skin, verts=12, radius_top=0.034, parent=p)
            sphere(0.031, (0, 0, 0), skin, parent=e)
            cylinder(0.026, 0.23, (0, 0, E - 0.365), skin, verts=12, radius_top=0.031, parent=e)
            self._hand(e, side, skin)
            self.arms.append(p)
            self.elbows.append(e)


class Citizen_asian(_Ancient):
    """Early imperial China: a crossed robe, a black sash and a topknot."""

    CULTURE = "asian"

    def _hair(self, m):
        return self.dress["black_hair"]

    def _torso(self, m):
        b, team, d = self.body, m["team"], self.dress
        # The robe, to the knee, its skirt wrapped and flaring.
        cylinder(0.162, 0.3, (0, 0, 0.6), team, verts=24, radius_top=0.126, parent=b)
        cylinder(0.122, 0.34, (0, 0, 0.91), team, verts=20, radius_top=0.112, parent=b)
        sphere(0.118, (0, 0, 1.055), team, scale=(0.82, 1.42, 0.42), parent=b)
        ring(0.161, 0.011, (0, 0, 0.455), d["collar_band"], parent=b, segments=28)  # dark hem band
        # The wrapped front: the outer panel's edge, banded dark, from the
        # left shoulder down across to the right hip and on down the skirt.
        band = MeshBuilder("collar_band")
        for dz, r in ((0.0, 0.017), (-0.026, 0.015)):
            band.tube([(0.03, 0.05, 1.12 + dz), (0.085, 0.02, 1.07 + dz), (0.115, -0.03, 0.99 + dz), (0.124, -0.075, 0.9 + dz), (0.125, -0.085, 0.83)], r, d["collar_band"], sides=6)
        band.tube([(0.03, -0.05, 1.12), (0.08, -0.035, 1.075), (0.1, -0.02, 1.05)], 0.014, d["collar_band"], sides=6)
        band.tube([(0.135, -0.09, 0.77), (0.15, -0.1, 0.6), (0.16, -0.105, 0.47)], 0.012, d["collar_band"], sides=6)
        band.finish(parent=b)
        # The white inner robe showing at the neck.
        inner = MeshBuilder("inner_collar")
        inner.tube([(0.0, 0.06, 1.11), (0.06, 0.04, 1.095), (0.1, 0.0, 1.06), (0.112, -0.03, 1.02)], 0.011, d["inner"], sides=5)
        inner.finish(parent=b)
        self._neck(m)
        # A broad black sash, knotted in front, its ends hanging.
        cylinder(0.13, 0.06, (0, 0, 0.8), d["black"], verts=20, parent=b)
        sphere(0.022, (0.128, 0.03, 0.8), d["black"], scale=(0.8, 1.2, 0.9), parent=b)
        for dy, tilt, length in ((0.02, 0.08, 0.2), (0.045, -0.05, 0.16)):
            box((0.01, 0.026, length), (0.135, dy, 0.79 - length / 2), d["black"], rot=(tilt, -0.06, 0), parent=b)

    def _hat(self, m):
        # Hair drawn up into a topknot, wrapped in black cloth, a wooden
        # pin through it.
        b, h, d = self.body, self.HEAD, self.dress
        sphere(0.09, (-0.012, 0, h + 0.028), self.hair, scale=(1.02, 0.96, 0.66), parent=b)
        sphere(0.042, (-0.01, 0, h + 0.1), d["black"], scale=(1.0, 0.95, 0.95), parent=b)
        cylinder(0.045, 0.022, (-0.01, 0, h + 0.07), d["black"], verts=16, parent=b)
        cylinder(0.006, 0.16, (-0.01, 0, h + 0.11), d["pin"], verts=6, rot=(math.pi / 2, 0, 0), parent=b)

    def _legs(self, m):
        d, skin = self.dress, m["skin"]
        self.legs, self.knees = [], []
        K = self.KNEE
        for side in (-1, 1):
            p, k = self._limb_pivots(side, True)
            cylinder(0.054, 0.31, (0, 0, -0.155), d["hemp"], verts=12, radius_top=0.058, parent=p)
            sphere(0.052, (0, 0, 0), d["hemp"], parent=k)
            cylinder(0.046, 0.26, (0, 0, K - 0.45), d["hemp"], verts=12, radius_top=0.05, parent=k)
            ring(0.04, 0.01, (0, 0, K - 0.58), d["hemp"], parent=k)  # gathered at the ankle
            # Bare feet on straw sandals, tied at the ankle.
            box((0.1, 0.05, 0.034), (0.025, 0, K - 0.627), skin, parent=k)
            sphere(0.026, (0.078, 0, K - 0.629), skin, scale=(1.0, 1.0, 0.65), parent=k)
            box((0.16, 0.066, 0.02), (0.032, 0, K - 0.651), d["straw"], parent=k)
            box((0.018, 0.058, 0.02), (0.06, 0, K - 0.624), d["straw"], parent=k)
            ring(0.033, 0.006, (0, 0, K - 0.605), d["straw"], parent=k)
            self.legs.append(p)
            self.knees.append(k)

    def _arms(self, m):
        # Wide sleeves, flaring to a dark-edged cuff below the elbow.
        team, skin, d = m["team"], m["skin"], self.dress
        self.arms, self.elbows = [], []
        E = self.ELBOW
        for side in (-1, 1):
            p, e = self._limb_pivots(side, False)
            cylinder(0.044, 0.26, (0, 0, -0.125), team, verts=12, radius_top=0.042, parent=p)
            sphere(0.044, (0, 0, 0), team, parent=e)
            cylinder(0.062, 0.14, (0, 0, E - 0.33), team, verts=14, radius_top=0.045, parent=e)
            ring(0.06, 0.01, (0, 0, E - 0.4), d["collar_band"], parent=e)
            cylinder(0.024, 0.08, (0, 0, E - 0.43), skin, verts=10, parent=e)  # wrist
            self._hand(e, side, skin)
            self.arms.append(p)
            self.elbows.append(e)

    def _work_kits(self, m, dust):
        super()._work_kits(m, dust)
        # Seed sown from a round woven basket on the left hip, slung on a
        # cord over the right shoulder, in place of the bag.
        sow = self.kits["sow"]
        _drop(sow[:3])
        b, d = self.body, self.dress
        basket = [
            cylinder(0.072, 0.09, (0.06, 0.18, 0.765), d["basket"], verts=18, radius_top=0.085, parent=b),
            ring(0.085, 0.009, (0.06, 0.18, 0.81), d["basket"], parent=b),
            sphere(0.075, (0.06, 0.18, 0.8), m["wheat"], scale=(1.0, 1.0, 0.22), parent=b),
        ]
        cord = MeshBuilder("basket_cord")
        cord.tube([(0.1, -0.12, 1.07), (0.13, -0.02, 0.97), (0.13, 0.08, 0.88), (0.08, 0.16, 0.81)], 0.008, d["black"], sides=5)
        basket.append(cord.finish(parent=b))
        sow[:3] = basket
