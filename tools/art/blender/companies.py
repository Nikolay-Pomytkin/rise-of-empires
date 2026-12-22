"""Medieval field equipment. Keep weapon pivots and grip choreography intact."""

import math

from citizen_sculpt import _loft
from kit import box, cylinder, paint, ring, sphere


def helmet(actor, m, culture, knight, bow):
    k, h, b = actor.kit, actor.HEAD, actor.body
    steel, gold, leather = k["steel"], k["brass"], k["strap"]

    def band(radius, tube, dz, mat):
        ring(radius, tube, (-0.022, 0, h + dz), mat, parent=b)

    def plate(radius, end, bottom, top, mat):
        cylinder(
            radius,
            top - bottom,
            (-0.022, 0, h + (top + bottom) * 0.5),
            mat,
            radius_top=end,
            verts=24,
            parent=b,
        )

    if culture == "asian":
        # Lacquered lamellae across the nape, cheek pieces and a flared brim.
        lacquer = paint("lacquer", (0.20, 0.19, 0.24), (0.041, 0.052, 0.08))
        for i in range(3):
            z = h - 0.073 + i * 0.041
            box(
                (0.084, 0.242 - 0.019 * i, 0.051),
                (-0.102 + 0.009 * i, 0, z),
                lacquer,
                parent=b,
            )
            box(
                (0.091, 0.245 - 0.019 * i, 0.009),
                (-0.103 + 0.009 * i, 0, z - 0.016),
                m["team"],
                parent=b,
            )
        plate(0.194 if bow else 0.148, 0.022, 0.012, 0.144, lacquer)
        band(0.182 if bow else 0.14, 0.01, 0.018, gold)
        plate(0.038, 0.014, 0.132, 0.181, gold)
        if not bow:
            sphere(
                0.047,
                (-0.046, 0, h + 0.197),
                m["team"],
                scale=(1.45, 0.83, 0.82),
                parent=b,
            )
            for side in (-1, 1):
                box(
                    (0.08, 0.026, 0.109),
                    (-0.018, side * 0.094, h - 0.026),
                    lacquer,
                    parent=b,
                )
                if knight:
                    box(
                        (0.022, 0.025, 0.168),
                        (0.065, side * 0.076, h + 0.109),
                        gold,
                        rot=(-side * 0.69, -0.18, 0),
                        parent=b,
                    )
    elif culture == "mediterranean":
        # A conical cap caught in folded linen. Gilt finial and face guard.
        plate(0.11, 0.012, 0.021, 0.203, gold if knight else steel)
        for i in range(3):
            ring(
                0.104,
                0.024,
                (-0.021, 0, h + 0.019 + i * 0.023),
                k["linen"] if i != 1 else m["team"],
                rot=(0.14 * (-1) ** i, -0.09, 0),
                parent=b,
            )
        sphere(0.019, (-0.022, 0, h + 0.201), gold, parent=b)
        box((0.071, 0.163, 0.141), (-0.097, 0, h - 0.054), k["linen"], parent=b)
        if not bow:
            box((0.02, 0.018, 0.104), (0.088, 0, h + 0.004), gold, parent=b)
    elif knight:
        # Great helm with a slit visor, cruciform brass reinforcement and rivets.
        plate(0.108, 0.119, -0.103, 0.098, steel)
        plate(0.119, 0.092, 0.098, 0.148, k["edge"])
        band(0.112, 0.008, -0.093, gold)
        band(0.116, 0.009, 0.092, gold)
        plate(0.119, 0.12, 0.004, 0.032, leather)
        box((0.018, 0.021, 0.195), (0.096, 0, h + 0.001), gold, parent=b)
        for side in (-1, 1):
            box(
                (0.015, 0.089, 0.014),
                (0.09, side * 0.045, h + 0.039),
                gold,
                rot=(0, 0, side * 0.37),
                parent=b,
            )
            for j in range(3):
                sphere(
                    0.009,
                    (0.087 - 0.01 * j, side * (0.036 + 0.019 * j), h - 0.045),
                    leather,
                    parent=b,
                )
    elif bow:
        plate(0.087, 0.065, 0.025, 0.19, m["team"])
        band(0.098, 0.032, 0.04, k["fur"])
        sphere(0.08, (-0.081, 0, h + 0.134), k["fur"], scale=(1, 0.87, 0.87), parent=b)
    else:
        # Low comb and a broad sloping kettle brim, visible from above.
        plate(0.153, 0.099, 0.0, 0.052, steel)
        band(0.15, 0.006, 0.004, k["edge"])
        plate(0.102, 0.079, 0.045, 0.132, steel)
        plate(0.079, 0.014, 0.132, 0.151, k["edge"])
        band(0.098, 0.009, 0.057, leather)
        box((0.178, 0.017, 0.023), (-0.025, 0, h + 0.143), steel, parent=b)


def coat(actor, m, culture, knight):
    k, b, team = actor.kit, actor.body, m["team"]
    steel, brass = k["steel"], k["brass"]
    mail = paint(
        "oiled mail", (0.25, 0.263, 0.295), (0.079, 0.084, 0.105), metallic=0.48
    )
    # Flared split skirt; keep colour on the shoulders, shield and hem.
    _loft(
        "skirt",
        b,
        team,
        ((0.57, 0.163, 0.178, 0), (0.62, 0.161, 0.17, 0), (0.80, 0.119, 0.139, 0)),
    )
    for z, r, mat in (
        (0.587, 0.165, brass),
        (0.61, 0.16, mail),
        (0.79, 0.14, k["strap"]),
    ):
        ring(r, 0.009, (0, 0, z), mat, parent=b)
    cloth = k["linen"] if culture == "european" else k["strap"]
    _loft(
        "breastplate" if knight else "gambeson",
        b,
        steel if knight else cloth,
        (
            (0.78, 0.123, 0.133, 0),
            (0.845, 0.126, 0.14, 0),
            (0.99, 0.15, 0.164, 0.009),
            (1.06, 0.132, 0.173, 0),
            (1.104, 0.093, 0.118, 0),
        ),
    )
    if culture == "european":
        if knight:
            for i in range(3):
                cylinder(
                    0.144 - i * 0.004,
                    0.049,
                    (0, 0, 0.815 + i * 0.045),
                    steel,
                    radius_top=0.133 - i * 0.004,
                    parent=b,
                )
            box((0.032, 0.071, 0.223), (-0.132, 0, 0.975), team, parent=b)
        else:
            for j in range(20):
                a = j * math.pi / 10
                sphere(
                    0.034,
                    (0.125 * math.cos(a), 0.136 * math.sin(a), 0.941),
                    cloth,
                    scale=(0.89, 1.05, 4.6),
                    parent=b,
                )
            for side in (-1, 1):
                box(
                    (0.04, 0.052, 0.373),
                    (side * 0.139, 0, 0.939),
                    k["strap"],
                    rot=(0.8, 0, 0),
                    parent=b,
                )
    else:
        for i in range(5):
            z = 0.842 + 0.052 * i
            r = 0.148 + 0.004 * min(i, 3)
            cylinder(
                r,
                0.055,
                (0, 0, z),
                mail if culture == "asian" else steel,
                radius_top=r - 0.013,
                verts=16,
                parent=b,
            )
            ring(r, 0.006, (0, 0, z - 0.022), team if i % 2 else brass, parent=b)
        if culture == "mediterranean":
            box((0.055, 0.25, 0.38), (-0.138, 0, 0.92), team, rot=(0, 0.2, 0), parent=b)
    ring(0.133, 0.022, (0, 0, 0.785), k["strap"], parent=b)
    box((0.036, 0.074, 0.04), (0.148, 0, 0.784), brass, parent=b)
    cylinder(0.065, 0.115, (0, 0, 1.11), mail, parent=b)
    for side in (-1, 1):
        for i in range(2 if knight or culture == "asian" else 1):
            sphere(
                0.093,
                (-0.003, (0.146 - i * 0.016) * side, 1.046 + i * 0.035),
                steel if i else team,
                scale=(1.18, 0.86, 0.56),
                parent=b,
            )
        if knight:
            ring(0.076, 0.007, (0, side * 0.132, 1.063), brass, parent=b)


def regiment(rig, culture, role):
    mounted = role in ("cavalry", "mounted_archer")
    knight = role == "cavalry"
    bow = "archer" in role
    base = rig.RIDER if mounted else rig

    class Soldier(base):
        def _hat(self, m):
            if role == "archer" and culture == "european":
                super()._hat(m)
            else:
                helmet(self, m, culture, knight, bow)

        def _torso(self, m):
            if bow:
                super()._torso(m)
                for z in (0.84, 0.885, 0.93):
                    ring(0.124, 0.012, (0, 0, z), self.kit["strap"], parent=self.body)
            else:
                coat(self, m, culture, knight)

    if not mounted:
        return Soldier

    class Rider(rig):
        RIDER = Soldier
        COAT = {
            "european": "bay" if knight else "chestnut",
            "asian": "chestnut" if knight else "grey",
            "mediterranean": "grey" if knight else "bay",
        }[culture]

    return Rider


def field_uniform(rig, culture, era):
    """Regional regiments retain the period weapon and hand grips."""
    if hasattr(rig, "RIDER"):

        class Mounted(rig):
            RIDER = field_uniform(rig.RIDER, culture, era)
            if era == "industrial":
                COAT = "coat_black" if culture == "asian" else "coat_dark_bay"

        return Mounted
    eastern = culture == "asian"

    class Regiment(rig):
        def _hat(self, m):
            b, h = self.body, self.HEAD
            buff = paint("cotton", (0.86, 0.72, 0.48), (0.39, 0.29, 0.19))
            ink = paint("midnight", (0.125, 0.172, 0.18), (0.031, 0.042, 0.07))
            brass = paint("fusilier_brass", (0.87, 0.64, 0.24), (0.33, 0.15, 0.034))
            cloth = ink if eastern else buff

            def cap(r, top, z, thick, mat):
                cylinder(
                    r, thick, (-0.02, 0, h + z), mat, radius_top=top, parent=b, verts=20
                )

            if era == "ancient":
                if eastern:
                    cap(0.122, 0.084, 0.065, 0.112, ink)
                    cap(0.153, 0.122, 0.017, 0.022, brass)
                    sphere(
                        0.046,
                        (-0.088, 0, h + 0.15),
                        m["team"],
                        scale=(1, 0.8, 1.44),
                        parent=b,
                    )
                    for side in (-1, 1):
                        box(
                            (0.144, 0.022, 0.097),
                            (-0.044, side * 0.097, h - 0.03),
                            ink,
                            parent=b,
                        )
                else:
                    cap(0.112, 0.04, 0.068, 0.141, brass)
                    for i in range(3):
                        ring(
                            0.105 - 0.007 * i,
                            0.026,
                            (-0.02, 0, h + 0.012 + 0.025 * i),
                            buff,
                            parent=b,
                        )
                    box((0.04, 0.188, 0.223), (-0.127, 0, h - 0.064), buff, parent=b)
            elif era == "industrial":
                if eastern:
                    cap(0.184, 0.044, 0.08, 0.124, ink)
                    cap(0.185, 0.182, 0.019, 0.012, brass)
                    sphere(0.037, (-0.02, 0, h + 0.163), m["team"], parent=b)
                else:
                    fez = paint("fez", (0.67, 0.062, 0.033), (0.21, 0.019, 0.013))
                    cap(0.109, 0.086, 0.082, 0.14, fez)
                    cap(0.114, 0.108, 0.019, 0.025, ink)
                    box(
                        (0.026, 0.024, 0.13), (-0.104, -0.064, h + 0.093), ink, parent=b
                    )
            else:
                # Field cap with a neck flap, or a sand canvas sun helmet.
                cap(0.124, 0.089, 0.068, 0.093, cloth)
                cap(0.115, 0.115, 0.027, 0.023, m["team"])
                if eastern:
                    box((0.108, 0.162, 0.017), (0.077, 0, h + 0.011), ink, parent=b)
                    box((0.043, 0.19, 0.172), (-0.121, 0, h - 0.041), ink, parent=b)
                else:
                    cap(0.169, 0.113, 0.016, 0.035, buff)
                    cap(0.085, 0.025, 0.12, 0.036, buff)

        def _torso(self, m):
            super()._torso(m)
            sash = (
                paint("drill", (0.10, 0.17, 0.23), (0.03, 0.039, 0.062))
                if eastern
                else paint("linen_wrap", (0.81, 0.65, 0.37), (0.43, 0.32, 0.17))
            )
            ring(0.126, 0.023, (0, 0, 0.80), sash, parent=self.body)
            ring(0.099, 0.021, (0, 0, 1.083), sash, parent=self.body)
            for side in (-1, 1):
                box(
                    (0.033, 0.044, 0.39),
                    (side * 0.139, 0, 0.946),
                    sash,
                    rot=(0.67, 0, 0),
                    parent=self.body,
                )

    return Regiment
