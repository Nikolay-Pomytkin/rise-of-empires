"""Alpine resource nodes for temperate and winter maps.

Each skyline is a sequence of ridge and saddle points. A second profile
defines the exposed buttresses below them. Both extend towards nearby nodes
so groups form a range. Snow settles according to slope, shelter and altitude.
"""

import math
import random

import numpy as np

# Each cell spans about two texels at the production sprite density.
GRID_SIZE = 337
HALF_SPAN = 2.28

# Far summit silhouettes in horizontal distance, camera depth, altitude.
CRESTS = [
    [
        (-2, 0, 0),
        (-1.64, 0.05, 0.53),
        (-1.49, 0.11, 1.16),
        (-1.29, 0.13, 1.43),
        (-1.16, 0.22, 1.94),
        (-0.99, 0.24, 1.79),
        (-0.70, 0.43, 2.27),
        (-0.48, 0.34, 2.59),
        (-0.19, 0.23, 3.44),
        (-0.07, 0.18, 3.64),
        (0.06, 0.14, 3.57),
        (0.34, 0.22, 2.83),
        (0.43, 0.28, 2.88),
        (0.62, 0.39, 2.32),
        (0.9, 0.47, 1.85),
        (1.1, 0.35, 2.04),
        (1.32, 0.08, 1.42),
        (1.61, 0.03, 0.79),
        (2, 0, 0),
    ],
    [
        (-2, 0, 0),
        (-1.7, 0, 0.96),
        (-1.48, 0.12, 1.47),
        (-1.2, 0.22, 1.85),
        (-0.83, 0.23, 2.06),
        (-0.69, 0.32, 2.12),
        (-0.56, 0.30, 2.15),
        (-0.29, 0.47, 1.89),
        (0.11, 0.37, 2.31),
        (0.27, 0.19, 2.82),
        (0.46, 0.17, 3.15),
        (0.68, 0.12, 3.02),
        (0.8, 0.1, 2.89),
        (0.95, 0.125, 2.04),
        (1.27, 0.07, 1.49),
        (1.39, 0.18, 1.67),
        (1.65, 0.07, 0.69),
        (2, 0, 0),
    ],
    [
        (-2, 0, 0),
        (-1.71, 0.04, 0.59),
        (-1.49, 0.11, 1.33),
        (-1.26, 0.14, 1.53),
        (-1.1, 0.19, 2.30),
        (-0.7, 0.24, 2.88),
        (-0.58, 0.3, 2.86),
        (-0.38, 0.38, 1.95),
        (-0.18, 0.41, 1.62),
        (0.31, 0.26, 1.74),
        (0.45, 0.21, 1.91),
        (0.61, 0.27, 1.79),
        (0.72, 0.3, 2.09),
        (0.88, 0.27, 2.21),
        (1.14, 0.17, 1.83),
        (1.41, 0.04, 1.56),
        (1.75, 0, 0.53),
        (2, 0, 0),
    ],
]
# Cross sections of the near shoulders, in horizontal distance and height.
SPURS = [
    [
        (-2, 0),
        (-1.5, 0.39),
        (-1.28, 0.74),
        (-1, 0.92),
        (-0.72, 0.72),
        (-0.5, 1.12),
        (-0.26, 1.34),
        (0.03, 1.1),
        (0.41, 1.98),
        (0.51, 1.92),
        (0.66, 1.12),
        (0.83, 0.8),
        (1.12, 1.11),
        (1.5, 0.41),
        (2, 0),
    ],
    [
        (-2, 0),
        (-1.53, 0.61),
        (-1.4, 0.8),
        (-1.27, 0.56),
        (-0.94, 1.16),
        (-0.58, 0.85),
        (-0.4, 1.49),
        (-0.23, 1.76),
        (-0.1, 1.71),
        (0.08, 0.88),
        (0.49, 1.38),
        (0.62, 1.17),
        (0.75, 1.65),
        (0.96, 0.94),
        (1.36, 0.68),
        (1.65, 0.43),
        (2, 0),
    ],
    [
        (-2, 0),
        (-1.51, 0.4),
        (-1.16, 0.96),
        (-0.82, 1.13),
        (-0.7, 0.86),
        (-0.44, 1.52),
        (-0.36, 1.64),
        (-0.26, 1.33),
        (0.02, 0.79),
        (0.24, 1.04),
        (0.4, 0.76),
        (0.72, 1.22),
        (0.92, 1.41),
        (1.24, 0.74),
        (1.58, 0.47),
        (2, 0),
    ],
]


def saturate(x):
    return np.clip(x, 0.0, 1.0)


def smooth(x):
    a = saturate(x)
    return a * a * (3.0 - 2.0 * a)


def blend(a, b, t):
    return a + (np.array(b) - a) * t[..., None]


def rnoise(x, y, seed):
    """Piecewise triangular interpolation in an irregular lattice."""
    rng = np.random.default_rng(seed)
    field = rng.uniform(-1, 1, (256, 256))
    i = np.floor(x).astype(int)
    j = np.floor(y).astype(int)
    s = x - i
    t = y - j
    m = np.minimum(s, t)
    return (
        (1.0 - np.maximum(s, t)) * field[j & 255, i & 255]
        + (s - m) * field[j & 255, (i + 1) & 255]
        + (t - m) * field[(j + 1) & 255, i & 255]
        + m * field[(j + 1) & 255, (i + 1) & 255]
    )


def blur(a, n):
    for _ in range(n):
        for axis in (0, 1):
            a = 0.5 * a + 0.25 * np.roll(a, 1, axis) + 0.25 * np.roll(a, -1, axis)
    return a


def range_mesh(k, winter):
    """Sample a sculpted height field. U follows screen right, V points away
    from the camera. X and Y are the corresponding world-space tile axes.
    """
    axis = np.linspace(-HALF_SPAN, HALF_SPAN, GRID_SIZE)
    U, V = np.meshgrid(axis, axis)
    ds = axis[1] - axis[0]

    def n(x, y, seed):
        return rnoise(x, y, seed + 287 * k)

    X = (U + V) * 0.707107
    Y = (V - U) * 0.707107
    outer = (abs(X) ** 7 + abs(Y) ** 7) ** (1 / 7)
    # Tilt and fracture the hanging wall. The break lines run down and away
    # from the high crest toward the shoulder of each buttress.
    s = U + V * (0.36, -0.31, 0.30)[k]
    u = (
        U * (0.84, 0.81, 0.845)[k]
        + 0.068 * n(2.9 * s, 3.9 * V, 2)
        + 0.031 * n(6 * s, 5 * V, 3)
        + 0.013 * n(14 * s, 11 * V, 4)
    )
    v = (
        0.80 * V
        + 0.081 * n(2.9 * U, 2.4 * V, 5)
        + 0.041 * n(6.4 * s, 5.1 * V, 6)
        + 0.012 * n(17 * s, 16 * V, 7)
    )
    xi, yi, zi = zip(*CRESTS[k])
    crest = np.interp(u, xi, yi)
    p = np.interp(u, xi, zi)
    # Cross sections at the crest, high cirque, shoulder and toe.
    t = saturate((crest - v) / np.maximum(0.14, 2.03 + crest - abs(u) * 0.79))
    w = u + (0.40, -0.37, 0.3)[k] * np.sin(t * 5.0) * (0.48 + 0.2 * u)
    shoulder = np.interp(u, *zip(*SPURS[k]))
    head = 1.0 - saturate(t / 0.52)
    back = (
        p
        * saturate(1.0 - (v - crest) / np.maximum(0.27, 1.99 - crest - abs(u) * 0.85))
        ** 1.12
    )
    slopes = np.where(
        t < 0.52,
        shoulder + (p - shoulder) * head,
        shoulder * saturate((1.0 - t) / 0.48) ** 1.43,
    )
    z = np.where(v < crest, slopes, back)
    # Work a fan of gullies into the front face, then fracture the remaining fins.
    ribs = n(w * 6.0, v * 1.2, 14) * 0.178 + n(w * 12.4 + 1.9 * v, v * 3.21, 22) * 0.105
    z += ribs * smooth(z / 0.43) * smooth(t / 0.18)
    z += (
        0.12 * n(s * 3.6, 5.0 * V, 19)
        + 0.044 * n(s * 11, V * 8.0, 21)
        + 0.018 * n(26 * U, V * 30.0, 45)
    ) * smooth(z / 0.6)
    z *= (0.865, 0.677, 0.437)[k]
    z += (
        0.165 * smooth((0.57 - t) / 0.46) * smooth(z / 0.95) * smooth((2.16 - z) / 1.45)
    )
    # Extended arêtes descend into long shoulders towards the neighbouring tiles.
    hollow = n(1.75 * U, 1.9 * V, 8) + 0.5 * n(5 * U, 6 * V, 898)
    ridge = (
        (0.74, 0.61, 0.56)[k]
        + 0.138 * hollow
        + 0.112 * np.sin(U * 4.9 + 1.7 * V - 0.5 * k)
    )
    z = np.maximum(z, ridge * smooth((2.19 - abs(U) * 0.64 - abs(V)) / 0.80))
    # Tilted strata with alternating resistant and friable beds.
    bedding = z - u * (0.43, -0.58, 0.27)[k] + 0.22 * v + 0.112 * n(u * 3, v * 3, 13)
    veins = np.sin(
        bedding * 16.0 + 1.87 * n(7 * u, 5 * v, 12) + 1.61 * n(3 * u, 4 * v, 166)
    )
    mids = smooth((z - 0.2) / 0.58) * smooth((p + 0.04 - z) / 0.23)
    z += mids * (
        0.031 * np.tanh(2.8 * np.sin(10 * bedding + 0.92 * n(3 * U, 3 * V, 466)))
        + 0.006 * np.tanh(2.1 * veins)
        + 0.003 * np.sin(59.0 * bedding)
    )
    z -= 0.105 * mids * np.maximum(0, 1.0 - 4.2 * abs(n(s * 5.0, 3 * V, 235)))
    z += 0.099 * n(4 * s, 2 * v, 42) * smooth(z / 0.68)
    foot = (
        0.86 * outer
        + 0.14 * np.hypot(U, V * 0.94)
        - 0.115 * n(4 * U, 4 * V, 28)
        - 0.055 * n(12 * U, 12 * V, 30)
    )
    # Erosion carves irregular talus fans into a narrow belt at the front.
    toe = smooth((-V + 0.32 * abs(U) - 0.25) / 1.14)
    basin = np.hypot(U * 0.67, (V - 0.164) * 1.19)
    folded = 0.24 * np.sin(4.48 * U + 1.83 * k + 0.61 * V + 0.59 * n(3 * U, 3 * V, 641))
    rim = (
        0.89 * basin
        + 0.11 * outer
        + folded
        + 0.098 * n(1.95 * U, 1.55 * V, 53)
        + 0.068 * n(7 * U, 5 * V, 883)
        + 0.043 * n(15 * U, 11 * V, 631)
    )
    foot = (1.0 - toe) * foot + toe * rim
    z = np.maximum(z, 0.073 + 0.027 * n(3 * u, 5 * v, 32) + 0.02 * n(9 * u, 9 * v, 44))
    z *= smooth((1.8 - foot) / (0.42 + toe * 0.11))
    z *= smooth((1.895 - outer) / 0.21)
    z *= smooth((2.18 - abs(U)) / 0.31) * smooth((2.125 - abs(V)) / 0.41)
    # Cut the horn's east spur down to a low scree slope at the edge of the range.
    if k == 0:
        z = np.minimum(z, (2.279 - U) / 0.55)
    z -= 0.004
    # Estimate snow drift by comparing the local slope against the lee slope
    # and curvature across a larger neighbourhood.
    soft = blur(z, 12)
    dy, dx = np.gradient(soft, ds)
    sl = np.hypot(dx, dy)
    ravine = (blur(soft, 43) - soft) / 0.085
    crystals = n(U * 38, V * 35, 74)
    scree = n(9 * U, 8 * V, 99) + 0.56 * n(18 * U, 16 * V, 87) + 0.34 * crystals
    ice = 0.94 if winter else 0.51
    snow = (
        ice
        + 0.45 * ravine
        + 0.25 * scree
        + 0.135 * dx
        + 0.08 * n(7 * s, 2 * v, 65)
        - 0.68 * sl
    )
    snow += smooth((soft - (1.63 if winter else 1.98)) / 0.87) * (
        1.10 if winter else 1.69
    )
    snow += (
        0.27 * n(2 * s, 2 * V, 81)
        + 0.53 * n(1.5 * U, 4 * V, 62)
        + 0.49 * n(1.6 * U, 2.9 * bedding + V, 24)
    )
    snow = smooth(0.49 + 0.95 * snow)
    if not winter:
        snow *= smooth((soft - (1.01, 0.93, 0.82)[k]) / 0.98)
    snow *= smooth(z / 0.018)
    z += 0.048 * blur(snow, 6)
    stone = np.array([0.10, 0.117, 0.147]) if winter else np.array([0.14, 0.134, 0.12])
    grain = (
        0.22 * veins
        + 0.29 * n(5 * U, 6 * V, 90)
        + 0.18 * scree
        + 0.17 * n(14 * U, 14 * V, 4)
    )
    rgb = stone[None, None, :] * np.maximum(0.28, 1.0 + grain[:, :, None])
    # Warmer broken beds and cooler shaded talus in the chutes.
    ochre = [0.266, 0.233, 0.208] if winter else [0.315, 0.261, 0.196]
    rgb = blend(rgb, ochre, 0.49 * smooth(n(s * 4, 3 * v, 71) + 0.19 * veins))
    if not winter:
        rgb = blend(
            rgb,
            [0.116, 0.134, 0.045],
            smooth(1.21 - soft * 0.94 + 0.31 * scree - 0.12 * sl),
        )
    # Displace breaking rock along the camera axes based on inclined joints in 3D.
    strength = smooth(z / 0.36) * (1.0 - 0.52 * blur(snow, 3))
    a = U * 0.96 + 0.21 * V + 0.29 * z
    b = 0.78 * V - 0.38 * z + U * 0.24
    f = (
        0.064 * n(a * 5, b * 4, 217)
        + 0.033 * n(a * 12, b * 9, 268)
        + 0.012 * n(a * 24, b * 24, 273)
    )
    j = (
        -0.065 * n(a * 4, b * 7, 213)
        + 0.025 * n(a * 11, b * 13, 287)
        + 0.012 * n(a * 27, b * 21, 296)
    )
    facet = n(a * 3.4, b * 4.8, 365) + 0.291 * n(a * 9.3, b * 8, 513)
    fault = np.tanh(facet * 7)
    j += 0.071 * fault
    f += 0.031 * fault
    z += strength * (0.042 * fault + 0.05 * n(a * 9, b * 13, 319))
    X += strength * (f + j) * 0.7071
    Y += strength * (j - f) * 0.7071
    fade = smooth(z / (0.14 + 0.19 * toe))
    # Raise the ridges after all slope and snow calculations. Leave the toe,
    # talus and treeline at their original heights, including their anchors.
    z *= 1.0 + 0.08 * smooth((z - 0.68) / 0.7)
    return X, Y, z, rgb, snow, fade


def foothills(k, winter, x, y, z):
    from mathutils import Vector
    from rares import Batch

    parts = Batch("Fallen slate and treeline")
    rng = random.Random(6891 + k * 173)

    def sample(u, v):
        if u * u + v * v > 1.975**2:
            return None
        i, j = [
            round((s + HALF_SPAN) * (GRID_SIZE - 1) / (2.0 * HALF_SPAN)) for s in (u, v)
        ]
        h = z[j, i]
        return Vector((x[j, i], y[j, i], max(h, 0.0)))

    def tint(c, s):
        return tuple(max(0, v * s) for v in c)

    slate = (0.115, 0.133, 0.16) if winter else (0.142, 0.131, 0.114)
    az = rng.uniform(-0.3, 0.3)
    # Scree slips collect along the foot of the gullies.
    for i in range(19):
        u0 = rng.uniform(-1.66, 1.66)
        v0 = rng.uniform(-1.72, -1.18) + abs(u0) ** 1.8 * 0.249
        r0 = rng.uniform(0.029, 0.121)
        for j in range(6):
            dv = rng.gauss(0, 0.131)
            base = sample(u0 + rng.gauss(0, 0.119) - dv * 0.35, v0 + dv)
            if base is None or base.z > 0.58:
                continue
            r = r0 * rng.uniform(0.24, 1.0) if j else r0
            turn = rng.uniform(-0.76, 0.38) + az
            tilt = (rng.uniform(-0.38, 0.44), -0.33)
            parts.blob(
                base,
                r,
                tint(slate, rng.uniform(0.63, 1.47)),
                scale=(1.28, 0.83, 0.91),
                jitter=0.19,
                rng=rng,
                turn=turn,
                tilt=tilt,
            )
            if winter and r > 0.072:
                parts.blob(
                    base + Vector((-0.065 * r, 0, r * 0.57)),
                    r * 0.73,
                    (0.743, 0.817, 0.947),
                    scale=(1.24, 0.77, 0.37),
                    jitter=0.18,
                    rng=rng,
                    turn=turn,
                    tilt=tilt,
                )
    twigs = random.Random(4101 + k)
    # Small firs gather only in pockets of earth below the talus.
    for u0, v0 in [
        [(-1.33, -0.51), (-0.67, -1.20), (0.47, -1.38), (0.98, -0.81)],
        [(-1.66, -0.18), (-0.26, -1.67), (0.17, -1.39), (1.42, -0.47)],
        [(-1.45, -0.54), (-0.9, -0.84), (0.47, -1.22), (0.78, -1.05)],
    ][k]:
        count = rng.randint(2, 5)
        for j in range(count):
            d = rng.uniform(-0.27, 0.27)
            base = sample(u0 + d, v0 + rng.uniform(-0.15, 0.15) + abs(d) * 0.3)
            if base is None or base.z > 0.67:
                continue
            height = rng.uniform(0.18, 0.36)
            up = Vector((0, 0, height))
            trunk = base - Vector((0, 0, 0.065))
            parts.tube(
                [trunk, base + up * 0.8], [0.012, 0.003], (0.053, 0.032, 0.016), sides=5
            )
            green = tint(
                (0.013, 0.048, 0.049) if winter else (0.022, 0.069, 0.028),
                rng.uniform(0.66, 1.37),
            )
            parts.tube(
                [base + up * 0.09, base + up * 0.38, base + up * 1.04],
                [0, 0.086 * height, 0],
                green,
                7,
            )
            for step in range(53):
                t = step / 53
                angle = step * 2.39996
                drop = twigs.uniform(-0.093, 0.031)
                p = base + up * (0.21 + 0.765 * t)
                width = (0.168 - 0.114 * t) * twigs.uniform(0.76, 1.36)
                axis = (
                    Vector((math.cos(angle) * width, math.sin(angle) * width, drop))
                    * height
                )
                r = height * (0.058 - 0.037 * t) * twigs.uniform(0.7, 1.12)
                needles = tint(green, twigs.uniform(0.65, 1.94))
                parts.tube(
                    [p, p + axis * 0.68, p + axis * 1.18 - up * 0.048],
                    [r * 0.7, r, 0],
                    needles,
                    4,
                )
                if winter and twigs.random() < 0.59:
                    q = p + up * 0.038
                    parts.tube(
                        [q, q + axis * 0.68, q + axis * 1.08 - up * 0.024],
                        [r * 0.71, r * 0.78, 0],
                        (0.463, 0.552, 0.661),
                        4,
                    )
    mesh = parts.finish().data
    mesh.polygons.foreach_set("use_smooth", np.zeros(len(mesh.polygons), dtype=bool))


def mountain(k, *, winter, desert=False):
    """Make one of three continuous ridges on a three-tile resource node."""
    import bpy

    x, y, z, rgb, snow, fade = range_mesh(k, winter)
    if desert:
        # Horizontal erosion benches step a sun-baked cap over iron-rich
        # sediment. Keep the alpine mesh's talus, gullies and contact fade.
        strata = z + .055*x - .023*y
        ledge = np.tanh(3.2*np.sin(strata*12))
        z = .81*z + .042*ledge*np.clip(z*2, 0, 1)
        ochre = np.stack((.58+.09*ledge, .28+.065*ledge, .13+.04*ledge), axis=2)
        rgb = ochre * (.54+1.5*rgb.mean(axis=2, keepdims=True))
        snow = np.zeros_like(snow)
    # Keep only triangles above the ground, then compact unreferenced vertices.
    ix = (
        np.arange(GRID_SIZE * GRID_SIZE).reshape(GRID_SIZE, GRID_SIZE)[:-1, :-1].ravel()
    )
    tris = np.concatenate(
        [
            np.stack([ix, ix + 1, ix + GRID_SIZE], 1),
            np.stack([ix + GRID_SIZE + 1, ix + GRID_SIZE, ix + 1], 1),
        ]
    )
    verts = np.stack((x, y, z), axis=2).reshape((-1, 3))
    tris = tris[np.min(verts[tris, 2], axis=1) > 0.0001]
    mesh = bpy.data.meshes.new("Cirque")
    live = np.unique(tris)
    tris = np.searchsorted(live, tris)
    mesh.from_pydata(verts[live].tolist(), [], tris.tolist())
    mesh.update()
    mesh.polygons.foreach_set("use_smooth", np.ones(len(tris), dtype=bool))
    rgba = mesh.color_attributes.new(name="Geology", type="FLOAT_COLOR", domain="POINT")
    rgba.data.foreach_set(
        "color",
        np.dstack((rgb, snow)).reshape((-1, 4))[live].astype(np.float32).ravel(),
    )
    alpha = mesh.attributes.new("Contact", type="FLOAT", domain="POINT")
    alpha.data.foreach_set("value", fade.ravel()[live].astype(np.float32))
    obj = bpy.data.objects.new("Hanging valley", mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.data.materials.append(rock_material(winter))
    foothills(k, winter, x, y, z)


def rock_material(winter):
    """Blend the rock grain and snow crust using the vertex snow mask."""
    import bpy

    mat = bpy.data.materials.new("Gneiss and firn")
    nt = mat.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 0.91
    attr = nt.nodes.new("ShaderNodeVertexColor")
    attr.layer_name = "Geology"
    attr_alpha = nt.nodes.new("ShaderNodeAttribute")
    attr_alpha.attribute_name = "Contact"
    nt.links.new(attr_alpha.outputs["Fac"], bsdf.inputs["Alpha"])

    def node(name):
        return nt.nodes.new("ShaderNode" + name)

    def link(a, b):
        if isinstance(a, (float, int, tuple)):
            b.default_value = a
        else:
            nt.links.new(a, b)

    def calc(op, a, b):
        nd = node("Math")
        nd.operation = op
        link(a, nd.inputs[0])
        link(b, nd.inputs[1])
        return nd.outputs[0]

    def mix(t, a, b):
        nd = node("MixRGB")
        link(t, nd.inputs[0])
        link(a, nd.inputs[1])
        link(b, nd.inputs[2])
        return nd.outputs[0]

    coord = node("TexCoord").outputs["Object"]

    def stone(scale, rough):
        nd = node("TexNoise")
        nd.inputs["Scale"].default_value = scale
        nd.inputs["Roughness"].default_value = rough
        nd.inputs["Detail"].default_value = 5.0
        link(coord, nd.inputs["Vector"])
        return nd.outputs["Fac"]

    wind = stone(9, 0.65)
    fleck = stone(41, 0.61)
    fraction = calc(
        "ADD",
        attr.outputs["Alpha"],
        calc("MULTIPLY", 1.72, calc("SUBTRACT", wind, 0.50)),
    )
    mask = node("MapRange")
    mask.inputs[1].default_value = 0.36
    mask.inputs[2].default_value = 0.6
    link(fraction, mask.inputs["Value"])
    ice = mask.outputs[0]
    tint = mix(
        calc("MULTIPLY", 1.25, wind), attr.outputs["Color"], (0.058, 0.065, 0.082, 1)
    )
    facet = calc("MULTIPLY", 0.73, fleck)
    rock = mix(facet, tint, attr.outputs["Color"])
    if not winter:
        rock = mix(0.57, rock, attr.outputs["Color"])
    snowmat = mix(wind, (0.55, 0.72, 0.93, 1.0), (1.13, 1.12, 1.11, 1.0))
    link(mix(ice, rock, snowmat), bsdf.inputs["Base Color"])
    bump = node("Bump")
    link(calc("SUBTRACT", 0.53, calc("MULTIPLY", ice, 0.40)), bump.inputs["Strength"])
    bump.inputs["Distance"].default_value = 0.046
    link(calc("ADD", wind, calc("MULTIPLY", 0.46, fleck)), bump.inputs["Height"])
    link(bump.outputs[0], bsdf.inputs["Normal"])
    return mat
