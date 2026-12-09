"""The Modern era's workplaces, one look for every culture: the farm, the
lumber camp, the mine, the granary, the lumber mill and the smelter, in
ribbed metal sheeting, structural steel and concrete, with machines in the
yard. Team colour goes on the vehicles, signs and painted bands. See
modern.py and render_all.py, "Eras"."""

import math
import random

import bpy
from mathutils import Euler, Vector

import fields
import models as mdl
import modern
from kit import MeshBuilder, Wall, box, cylinder, lumpy, paint, ring, sphere, tint, variants

# Heights of the looks that stand taller than the plain ones (`render_all`).
TOPS = {"mine": 1.7, "granary": 2.0, "smelter": 2.15}
# Portrait framing where the look differs: look-at target and framed size.
PORTRAIT_FRAMING = {
    "mine": ((0, 0, 0.66), 2.7),
    "granary": ((0, 0, 0.8), 2.9),
    "smelter": ((0, 0, 0.85), 3.0),
}


def mats():
    """The era's palette plus the yards' own materials."""
    m = modern.mats()
    m.update(
        {
            "galv": paint("modwrk_galv", (0.6, 0.62, 0.64), (0.44, 0.46, 0.48), scale=5, roughness=0.42, metallic=0.55),
            "clad": paint("modwrk_clad", (0.45, 0.52, 0.56), (0.34, 0.4, 0.43), scale=6, roughness=0.5, metallic=0.25),
            "clad_light": paint("modwrk_clad_light", (0.76, 0.75, 0.7), (0.6, 0.59, 0.55), scale=6, roughness=0.5, metallic=0.15),
            "clad_dark": paint("modwrk_clad_dark", (0.31, 0.34, 0.36), (0.22, 0.24, 0.26), scale=6, roughness=0.5, metallic=0.3),
            "girder": paint("modwrk_girder", (0.3, 0.32, 0.34), (0.2, 0.21, 0.23), roughness=0.5, metallic=0.45),
            "rust": paint("modwrk_rust", (0.31, 0.17, 0.1), (0.17, 0.1, 0.06), scale=10, roughness=0.8),
            "slag": paint("modwrk_slag", (0.25, 0.23, 0.22), (0.13, 0.12, 0.12), scale=9),
            "spoil": paint("modwrk_spoil", (0.4, 0.37, 0.34), (0.24, 0.22, 0.2), scale=8),
            "gravel": paint("modwrk_gravel", (0.5, 0.48, 0.45), (0.36, 0.34, 0.32), scale=16),
            "sawn": paint("modwrk_sawn", (0.84, 0.68, 0.46), (0.66, 0.5, 0.3), scale=12),
            "sawdust": paint("modwrk_sawdust", (0.8, 0.66, 0.45), (0.62, 0.48, 0.3), scale=14),
            "hazard": paint("modwrk_hazard", (0.9, 0.66, 0.1), (0.72, 0.5, 0.06), roughness=0.5),
            "belt": paint("modwrk_belt", (0.12, 0.12, 0.13), (0.07, 0.07, 0.08), roughness=0.7),
            "post": paint("modwrk_post", (0.42, 0.38, 0.3), (0.28, 0.25, 0.19), scale=10),
            "refractory": paint("modwrk_refractory", (0.62, 0.5, 0.42), (0.46, 0.36, 0.3), scale=8),
            "grain": paint("modwrk_grain", (0.86, 0.7, 0.38), (0.68, 0.52, 0.24), scale=18),
        }
    )
    return m


# Pieces --------------------------------------------------------------------------


def beam(mb, a, b, w, mat, h=None):
    """A straight member of square (or w by h) section from a to b."""
    a, b = Vector(a), Vector(b)
    h = w if h is None else h
    d = (b - a).normalized()
    side = d.cross(Vector((0.0, 0.0, 1.0)))
    if side.length < 1e-4:
        side = Vector((1.0, 0.0, 0.0))
    side.normalize()
    up = side.cross(d).normalized()
    s, u = side * (w / 2), up * (h / 2)

    def loop(c):
        return [c - s - u, c + s - u, c + s + u, c - s + u]

    mb.hexa(loop(a) + loop(b), mat)


def _slab(mb, p, u, v, n, mat):
    pts = [p, p + u, p + u + v, p + v]
    mb.hexa(pts + [q + n for q in pts], mat)


def sheet(mb, p, u, v, mat, out=None, pitch=0.045, rib=0.01, thick=0.01):
    """Ribbed metal sheeting from corner `p` spanning `u` (across the ribs)
    and `v` (along them), facing `out` (by default the upward side), with a
    trapezoid rib every `pitch`."""
    p, u, v = Vector(p), Vector(u), Vector(v)
    if out is None:
        out = u.cross(v).normalized()
        if out.z < 0:
            out = -out
    out = Vector(out).normalized()
    _slab(mb, p, u, v, out * thick, mat)
    ln = u.length
    ud = u / ln
    n = max(1, round(ln / pitch))
    step = ln / n
    base = p + out * thick
    for k in range(n):
        c = (k + 0.5) * step
        b0, b1 = base + ud * (c - step * 0.27), base + ud * (c + step * 0.27)
        t0, t1 = b0 + ud * (step * 0.13) + out * rib, b1 - ud * (step * 0.13) + out * rib
        mb.hexa([b0, b1, t1, t0, b0 + v, b1 + v, t1 + v, t0 + v], mat)


def _axes(wall):
    """A wall's direction along its face and its outward normal."""
    if wall.axis == "x":
        return Vector((0.0, 1.0, 0.0)), Vector((wall.sign, 0.0, 0.0))
    return Vector((1.0, 0.0, 0.0)), Vector((0.0, wall.sign, 0.0))


def _panels(u0, u1, z0, z1, holes):
    """The rectangles of u0..u1 by z0..z1 left around `holes`."""
    zs = {z0, z1}
    for h in holes:
        zs |= {z for z in (h[2], h[3]) if z0 < z < z1}
    zs = sorted(zs)
    out = []
    for za, zb in zip(zs, zs[1:]):
        pieces = [(u0, u1)]
        for hu0, hu1, hz0, hz1 in holes:
            if zb <= hz0 + 1e-6 or za >= hz1 - 1e-6:
                continue
            nxt = []
            for pa, pb in pieces:
                if pb <= hu0 or pa >= hu1:
                    nxt.append((pa, pb))
                    continue
                if hu0 - pa > 0.01:
                    nxt.append((pa, hu0))
                if pb - hu1 > 0.01:
                    nxt.append((hu1, pb))
            pieces = nxt
        out += [(pa, pb, za, zb) for pa, pb in pieces]
    return out


def clad(mb, wall, u0, u1, z0, z1, mat, holes=(), pitch=0.045, rib=0.01, thick=0.012):
    """Ribbed sheeting on a wall face from u0..u1 and z0..z1, ribs upright
    and on one grid across the panels, leaving `holes` (u0, u1, z0, z1)."""
    along, normal = _axes(wall)
    up = Vector((0.0, 0.0, 1.0))
    count = int((u1 - u0) / pitch)
    for a, b, za, zb in _panels(u0, u1, z0, z1, holes):
        _slab(mb, Vector(wall.pt(a, za)), along * (b - a), up * (zb - za), normal * thick, mat)
        for k in range(count):
            c = u0 + (k + 0.5) * pitch
            if c - pitch * 0.27 < a - 1e-6 or c + pitch * 0.27 > b + 1e-6:
                continue
            b0, b1 = Vector(wall.pt(c - pitch * 0.27, za, thick)), Vector(wall.pt(c + pitch * 0.27, za, thick))
            t0, t1 = Vector(wall.pt(c - pitch * 0.14, za, thick + rib)), Vector(wall.pt(c + pitch * 0.14, za, thick + rib))
            h = up * (zb - za)
            mb.hexa([b0, b1, t1, t0, b0 + h, b1 + h, t1 + h, t0 + h], mat)


def clad_gable(mb, wall, u0, u1, z, rise, mat, pitch=0.045, rib=0.01, thick=0.012):
    """The triangle of ribbed sheeting in a gable end above z."""
    _, normal = _axes(wall)
    uc, half = (u0 + u1) / 2, (u1 - u0) / 2
    tri = [Vector(wall.pt(u0, z)), Vector(wall.pt(u1, z)), Vector(wall.pt(uc, z + rise))]
    mb.loft([tri, [p + normal * thick for p in tri]], mat)
    for k in range(int((u1 - u0) / pitch)):
        c = u0 + (k + 0.5) * pitch
        top = z + rise * (1.0 - (abs(c - uc) + pitch * 0.27) / half)
        if top - z < 0.015:
            continue
        b0, b1 = Vector(wall.pt(c - pitch * 0.27, z, thick)), Vector(wall.pt(c + pitch * 0.27, z, thick))
        t0, t1 = Vector(wall.pt(c - pitch * 0.14, z, thick + rib)), Vector(wall.pt(c + pitch * 0.14, z, thick + rib))
        h = Vector((0.0, 0.0, top - z))
        mb.hexa([b0, b1, t1, t0, b0 + h, b1 + h, t1 + h, t0 + h], mat)


def gable_core(mb, x0, x1, y0, y1, z, rise, mat, along="x"):
    """The solid triangle under a gable roof, ridge along `along`."""
    if along == "x":
        yc = (y0 + y1) / 2
        ends = [[Vector((x, y0, z)), Vector((x, y1, z)), Vector((x, yc, z + rise))] for x in (x0, x1)]
    else:
        xc = (x0 + x1) / 2
        ends = [[Vector((x0, y, z)), Vector((x1, y, z)), Vector((xc, y, z + rise))] for y in (y0, y1)]
    mb.loft(ends, mat)


def ribbed_gable(mb, x0, x1, y0, y1, z, rise, mat, along="x", oh=0.05, cap=None):
    """A low-pitched gable roof of ribbed sheeting over x0..x1 by y0..y1 with
    its eaves at z and ridge along `along`, ribs running down the slopes."""
    if along == "x":
        yc, run = (y0 + y1) / 2, (y1 - y0) / 2
        s = rise / run
        for sgn in (-1, 1):
            eave = Vector((x0 - oh, yc + sgn * (run + oh), z - s * oh))
            sheet(mb, eave, Vector((x1 - x0 + 2 * oh, 0, 0)), Vector((0, -sgn * (run + oh), rise + s * oh)), mat)
        if cap is not None:
            mb.box(((x0 + x1) / 2, yc, z + rise + 0.012), (x1 - x0 + 2 * oh, 0.06, 0.022), cap)
    else:
        xc, run = (x0 + x1) / 2, (x1 - x0) / 2
        s = rise / run
        for sgn in (-1, 1):
            eave = Vector((xc + sgn * (run + oh), y0 - oh, z - s * oh))
            sheet(mb, eave, Vector((0, y1 - y0 + 2 * oh, 0)), Vector((-sgn * (run + oh), 0, rise + s * oh)), mat)
        if cap is not None:
            mb.box((xc, (y0 + y1) / 2, z + rise + 0.012), (0.06, y1 - y0 + 2 * oh, 0.022), cap)


def roller_door(mb, wall, u, w, h, mat, frame, out=0.0, open_h=0.0):
    """A roller shutter: horizontal slats in a steel frame, its roll box on
    top, rolled up to `open_h`."""
    along, normal = _axes(wall)
    p = Vector(wall.pt(u - w / 2, open_h, out))
    sheet(mb, p, Vector((0, 0, h - open_h)), along * w, mat, out=normal, pitch=0.028, rib=0.004, thick=0.006)
    wall.mbox(mb, u, open_h + 0.006, w, 0.012, 0.016, frame, out=out)
    for s in (-1, 1):
        wall.mbox(mb, u + s * (w / 2 + 0.012), h / 2, 0.024, h, 0.03, frame, out=out)
    wall.mbox(mb, u, h + 0.03, w + 0.06, 0.06, 0.05, frame, out=out)


def window(mb, wall, u, z, w, h, m, lit=False, out=0.0):
    """A steel-framed window set into the wall."""
    wall.mbox(mb, u, z, w, h, 0.01, m["lit"] if lit else m["curtain"], out=out - 0.002)
    for s in (-1, 1):
        wall.mbox(mb, u + s * w / 2, z, 0.016, h + 0.016, 0.03, m["mullion"], out=out)
        wall.mbox(mb, u, z + s * h / 2, w, 0.016, 0.03, m["mullion"], out=out)
    wall.mbox(mb, u, z, 0.01, h, 0.022, m["mullion"], out=out)


def plate_sign(m, wall, u, z, w, h, out=0.025):
    """A team-coloured company sign on a steel frame."""
    wall.box(u, z, w + 0.02, h + 0.02, 0.012, m["mullion"], out=out, bevel=False)
    wall.box(u, z, w, h, 0.02, m["team"], out=out + 0.004)


def yard_sign(m, x, y, rot=0.0, w=0.24, h=0.12, post=0.3):
    """A sign at the gate: a team board between two steel posts."""
    root = mdl._root(x, y, 0.0, rot)
    for dx in (-w / 2 + 0.02, w / 2 - 0.02):
        cylinder(0.01, post, (dx, 0, post / 2), m["galv"], verts=8, parent=root)
    box((w, 0.016, h), (0, 0, post - h / 2), m["team"], parent=root)
    box((w + 0.02, 0.01, 0.012), (0, 0, post + 0.01), m["mullion"], parent=root, bevel=False)
    return root


def _wheel(m, parent, x, y, r, w, hub=None, lugs=0, zc=None):
    """A tyre (axle along Y) on a steel rim; `lugs` adds tractor tread."""
    rot = (math.radians(90), 0, 0)
    zc = r if zc is None else zc
    cylinder(r, w, (x, y, zc), m["rubber"], verts=20, rot=rot, parent=parent)
    cylinder(r * 0.6, w + 0.004, (x, y, zc), hub or m["galv"], verts=16, rot=rot, parent=parent)
    cylinder(r * 0.22, w + 0.012, (x, y, zc), m["girder"], verts=10, rot=rot, parent=parent)
    if lugs:
        mb = MeshBuilder("lugs")
        for k in range(lugs):
            a = 2 * math.pi * k / lugs
            side = 1 if k % 2 else -1
            mb.box((x + r * math.cos(a), y + side * w * 0.2, zc + r * math.sin(a)), (0.016, w * 0.62, 0.016), m["rubber"], rot=(0, -(a + math.pi / 2), 0))
        mb.finish(parent=parent)


def _rounded(points, d=0.06, n=4):
    """A polyline with its corners rounded over `d` either side."""
    pts = [Vector(p) for p in points]
    out = [pts[0]]
    for a, b, c in zip(pts, pts[1:], pts[2:]):
        da, dc = min(d, (b - a).length / 2), min(d, (c - b).length / 2)
        p0, p2 = b + (a - b).normalized() * da, b + (c - b).normalized() * dc
        for k in range(n + 1):
            t = k / n
            out.append(p0 * (1 - t) ** 2 + b * 2 * t * (1 - t) + p2 * t * t)
    out.append(pts[-1])
    return out


def duct(mb, points, r, mat, sides=12, d=None, flanges=None):
    """A round duct or pipe along a polyline, its bends rounded, with
    flange rings at the joints."""
    path = _rounded(points, d if d is not None else r * 1.6)
    mb.tube(path, r, mat, sides=sides)
    if flanges is not None:
        for a, b in zip(points, points[1:]):
            a, b = Vector(a), Vector(b)
            for t in (0.25, 0.75):
                p = a.lerp(b, t)
                dd = (b - a).normalized() * 0.006
                mb.tube([p - dd, p + dd], r * 1.15, flanges, sides=sides)


def heap(m, x, y, r, mat, seed=0, squash=0.55, chunks=(), chunk_r=0.035):
    """A heap of loose material with a few lumps rolled off its foot."""
    pile = sphere(r, (x, y, 0.0), mat, scale=(1.0, 0.9, squash), subdiv=3)
    lumpy(pile, strength=r * 0.18, size=r * 0.5, seed=seed)
    rng = random.Random(seed)
    for k in range(6):
        a = rng.uniform(0, 2 * math.pi)
        d = r * rng.uniform(0.95, 1.2)
        cm = chunks[k % len(chunks)] if chunks else mat
        lump = sphere(chunk_r * rng.uniform(0.6, 1.1), (x + d * math.cos(a), y + d * 0.9 * math.sin(a), 0.01), cm, subdiv=1, smooth=False)
        lumpy(lump, strength=0.01, size=0.03, seed=seed + k)
    return pile


def _offcuts(m, x, y, seed=0):
    """Slabs and offcuts tossed in a heap by the saw, bark still on them."""
    rng = random.Random(seed)
    mb = MeshBuilder("offcuts")
    for k in range(16):
        a, d = rng.uniform(0, 2 * math.pi), rng.uniform(0.0, 0.12)
        z = 0.012 + (0.12 - d) * 0.5 + rng.uniform(0, 0.01)
        mat = m["bark"] if k % 3 == 0 else rng.choice(variants(m["sawn"], 0.1))
        mb.box((x + d * math.cos(a), y + d * math.sin(a), z), (rng.uniform(0.14, 0.26), rng.uniform(0.025, 0.05), 0.014), mat, rot=(rng.uniform(-0.3, 0.3), rng.uniform(-0.3, 0.3), rng.uniform(0, math.pi)))
    mb.finish()


def scrap_heap(m, x, y, r, seed=0):
    """Scrap steel waiting for the furnace: a rusty heap bristling with
    sections of beam, pipe, plate and crushed sheet."""
    pile = sphere(r, (x, y, 0.0), tint(m["rust"], 0.85), scale=(1.0, 0.8, 0.5), subdiv=3)
    lumpy(pile, strength=r * 0.25, size=r * 0.35, seed=seed)
    rng = random.Random(seed)
    mb = MeshBuilder("scrap")
    rusts = [m["rust"], tint(m["rust"], 0.75), tint(m["rust"], 1.2, warm=0.05), m["girder"], m["clad"], m["galv"]]
    for k in range(40):
        a, d = rng.uniform(0, 2 * math.pi), r * math.sqrt(rng.uniform(0.0, 1.0)) * 1.05
        px, py = x + d * math.cos(a), y + 0.8 * d * math.sin(a)
        zz = 0.01 + 0.5 * r * max(0.0, 1.0 - (d / r) ** 2) + rng.uniform(-0.01, 0.02)
        mat = rusts[0] if k % 3 == 0 else rng.choice(rusts)
        rot = (rng.uniform(-0.7, 0.7), rng.uniform(-0.7, 0.7), rng.uniform(0, math.pi))
        kind = k % 5
        c = Vector((px, py, zz))
        if kind == 0:
            # A length of I-beam.
            ln = rng.uniform(0.12, 0.24)
            mb.box(c, (ln, 0.006, 0.03), mat, rot=rot)
            for dz in (-0.014, 0.014):
                off = Euler(rot).to_matrix() @ Vector((0, 0, dz))
                mb.box(c + off, (ln, 0.026, 0.005), mat, rot=rot)
        elif kind == 1:
            dv = Euler(rot).to_matrix() @ Vector((1, 0, 0)) * rng.uniform(0.06, 0.11)
            mb.tube([c - dv, c + dv], rng.uniform(0.01, 0.022), mat, sides=8, smooth=False)
        elif kind == 2:
            mb.box(c, (rng.uniform(0.06, 0.12), rng.uniform(0.05, 0.1), 0.006), mat, rot=rot)
        elif kind == 3:
            # Crushed sheet: two plates folded against each other.
            mb.box(c, (0.08, 0.06, 0.006), mat, rot=rot)
            mb.box(c + Vector((0.02, 0.0, 0.015)), (0.07, 0.05, 0.006), mat, rot=(rot[0] + 0.9, rot[1], rot[2]))
        else:
            mb.box(c, (rng.uniform(0.03, 0.06),) * 2 + (rng.uniform(0.02, 0.04),), mat, rot=rot)
    mb.finish()
    return pile


def drum(m, x, y, z=0.0, mat=None, r=0.042, h=0.12):
    """A steel oil drum with rolling hoops."""
    mat = mat or m["clad"]
    cylinder(r, h, (x, y, z + h / 2), mat, verts=14)
    for zz in (0.33, 0.66):
        ring(r + 0.002, 0.004, (x, y, z + h * zz), tint(mat, 0.85), segments=14)
    cylinder(r * 0.86, 0.004, (x, y, z + h + 0.001), tint(mat, 0.8), verts=14)


def lumber_pack(m, x, y, z=0.0, rot=0.0, length=0.5, width=0.24, layers=5, wrap=None, seed=0):
    """A package of sawn boards along local X: layers on stickers, steel
    banded, on bearers. `wrap` covers its top and sides in sheeting."""
    rng = random.Random(seed)
    mb = MeshBuilder("lumber")
    shades = variants(m["sawn"], 0.08)
    bh, bw = 0.022, 0.05
    n = max(2, int(width / (bw + 0.004)))
    gap = (width - n * bw) / max(1, n - 1)
    for dx in (-length * 0.36, 0.0, length * 0.36):
        mb.box((dx, 0, 0.016), (0.045, width + 0.03, 0.032), tint(m["wood"], 0.8))
    zc = 0.032
    for level in range(layers):
        for k in range(n):
            yy = -width / 2 + bw / 2 + k * (bw + gap)
            mb.box((rng.uniform(-0.008, 0.008), yy, zc + bh / 2), (length - rng.uniform(0.0, 0.025), bw, bh), rng.choice(shades))
        zc += bh
        if level < layers - 1:
            for dx in (-length * 0.4, 0.0, length * 0.4):
                mb.box((dx, 0, zc + 0.004), (0.014, width, 0.008), tint(m["wood"], 0.85))
            zc += 0.008
    if wrap is not None:
        mb.box((0, 0, zc - (zc - 0.04) / 2 + 0.006), (length + 0.012, width + 0.012, zc - 0.04 + 0.012), wrap)
    for dx in (-length * 0.28, length * 0.28):
        mb.box((dx, 0, zc + 0.008), (0.012, width + 0.016, 0.004), m["iron"])
        for s in (-1, 1):
            mb.box((dx, s * (width / 2 + 0.008), (zc + 0.032) / 2), (0.012, 0.004, zc - 0.032), m["iron"])
    obj = mb.finish(loc=(x, y, z))
    obj.rotation_euler = (0, 0, rot)
    return obj


def wire_fence(m, a, b, spacing=0.24, h=0.28, strands=3, end_posts=True):
    """A wire fence from a to b: timber posts with steel stakes between and
    taut galvanized strands."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    n = max(1, round(ln / spacing))
    for k in range(n + 1):
        if not end_posts and k in (0, n):
            continue
        t = k / n
        x, y = ax + (bx - ax) * t, ay + (by - ay) * t
        if k % 3 == 0:
            cylinder(0.02, h + 0.03, (x, y, (h + 0.03) / 2), m["post"], verts=8)
            cylinder(0.02, 0.008, (x, y, h + 0.034), tint(m["post"], 1.25), verts=8)
        else:
            box((0.014, 0.022, h), (x, y, h / 2), m["clad_dark"], rot=(0, 0, ang), bevel=False)
    for k in range(strands):
        z = h * (0.38 + 0.6 * k / max(1, strands - 1))
        box((ln, 0.006, 0.006), ((ax + bx) / 2, (ay + by) / 2, z), m["galv"], rot=(0, 0, ang), bevel=False)


# Vehicles -------------------------------------------------------------------------


def tractor(m, x, y, z=0.0, rot=0.0):
    """A farm tractor in team colours, heading +X: big lugged rear wheels
    under mudguards, a long bonnet, a glass cab with a beacon on the roof."""
    root = mdl._root(x, y, z, rot)
    body, dark = m["team"], m["girder"]
    for s in (-1, 1):
        _wheel(m, root, -0.1, s * 0.1, 0.088, 0.06, lugs=18)
        _wheel(m, root, 0.15, s * 0.076, 0.052, 0.038, lugs=12)
    box((0.36, 0.07, 0.05), (0.03, 0, 0.085), dark, parent=root)
    box((0.05, 0.12, 0.04), (0.15, 0, 0.055), dark, parent=root)
    box((0.05, 0.25, 0.035), (-0.1, 0, 0.088), dark, parent=root)
    box((0.2, 0.094, 0.08), (0.1, 0, 0.148), body, parent=root)
    box((0.19, 0.078, 0.02), (0.1, 0, 0.192), body, parent=root)
    box((0.01, 0.076, 0.062), (0.202, 0, 0.142), dark, parent=root)
    for s in (-1, 1):
        box((0.006, 0.02, 0.012), (0.205, s * 0.03, 0.183), m["lamp"], parent=root, bevel=False)
        for k in range(3):
            box((0.05, 0.004, 0.006), (0.12, s * 0.048, 0.13 + 0.018 * k), dark, parent=root, bevel=False)
    box((0.035, 0.1, 0.04), (0.228, 0, 0.088), m["iron"], parent=root)
    cx0, cx1 = -0.19, -0.01
    cx = (cx0 + cx1) / 2
    box((cx1 - cx0, 0.15, 0.04), (cx, 0, 0.13), body, parent=root)
    box((cx1 - cx0 - 0.01, 0.14, 0.15), (cx, 0, 0.225), m["curtain"], parent=root)
    for px in (cx0 + 0.006, cx1 - 0.006):
        for s in (-1, 1):
            box((0.012, 0.012, 0.16), (px, s * 0.071, 0.225), dark, parent=root)
    box((cx1 - cx0 + 0.03, 0.17, 0.022), (cx, 0, 0.311), body, parent=root)
    box((cx1 - cx0 - 0.02, 0.13, 0.01), (cx, 0, 0.326), m["render"], parent=root, bevel=False)
    sphere(0.011, (cx - 0.04, 0.05, 0.335), m["hazard"], parent=root)
    for s in (-1, 1):
        for dx, dz, ang in ((-0.07, 0.168, -0.75), (0.0, 0.192, 0.0), (0.07, 0.168, 0.75)):
            box((0.07, 0.074, 0.01), (-0.1 + dx, s * 0.1, dz), body, rot=(0, ang, 0), parent=root)
        box((0.004, 0.03, 0.022), (cx1 + 0.01, s * 0.1, 0.27), m["mullion"], parent=root, bevel=False)
        box((0.02, 0.022, 0.006), (cx1 + 0.002, s * 0.087, 0.27), m["mullion"], parent=root, bevel=False)
    cylinder(0.008, 0.17, (0.04, 0.036, 0.26), m["galv"], verts=8, parent=root)
    box((0.02, 0.016, 0.004), (0.04, 0.036, 0.348), m["galv"], rot=(0, 0.3, 0), parent=root, bevel=False)
    box((0.05, 0.1, 0.02), (-0.23, 0, 0.1), dark, parent=root)
    for s in (-1, 1):
        box((0.06, 0.012, 0.012), (-0.25, s * 0.04, 0.07), dark, rot=(0, 0.4, 0), parent=root)
    return root


def _truck_cab(m, root, xf, body, w=0.17):
    """A cab-over truck cab, its front face at local x = xf (facing +X)."""
    x0 = xf - 0.13
    cx = (x0 + xf) / 2
    box((0.13, w, 0.17), (cx, 0, 0.185), body, parent=root)
    box((0.008, w - 0.02, 0.066), (xf + 0.001, 0, 0.226), m["curtain"], parent=root, bevel=False)
    for s in (-1, 1):
        box((0.06, 0.006, 0.056), (xf - 0.045, s * (w / 2 + 0.001), 0.226), m["curtain"], parent=root, bevel=False)
        box((0.028, 0.004, 0.004), (xf + 0.006, s * (w / 2 + 0.012), 0.255), m["mullion"], parent=root, bevel=False)
        box((0.006, 0.012, 0.04), (xf + 0.018, s * (w / 2 + 0.02), 0.235), m["rubber"], parent=root, bevel=False)
        box((0.04, 0.016, 0.012), (xf - 0.06, s * (w / 2 + 0.006), 0.075), m["girder"], parent=root)
        box((0.006, 0.026, 0.014), (xf + 0.003, s * (w / 2 - 0.022), 0.112), m["lamp"], parent=root, bevel=False)
    box((0.006, w - 0.06, 0.045), (xf + 0.002, 0, 0.145), m["girder"], parent=root, bevel=False)
    for k in range(3):
        box((0.004, w - 0.064, 0.004), (xf + 0.005, 0, 0.13 + 0.015 * k), m["mullion"], parent=root, bevel=False)
    box((0.022, w + 0.01, 0.03), (xf + 0.008, 0, 0.086), m["girder"], parent=root)
    box((0.08, w - 0.012, 0.04), (cx - 0.02, 0, 0.285), body, rot=(0, 0.28, 0), parent=root)
    return x0


def _truck_chassis(m, root, xf, tail, axles, w=0.17):
    """Chassis rails from behind the cab to `tail`, the steer axle under the
    cab and the drive axles at `axles` (local x)."""
    box((xf - tail, 0.1, 0.03), ((xf + tail) / 2 - 0.02, 0, 0.075), m["girder"], parent=root)
    for s in (-1, 1):
        _wheel(m, root, xf - 0.07, s * (w / 2 - 0.012), 0.048, 0.03, hub=m["galv"])
        for ax in axles:
            _wheel(m, root, ax, s * (w / 2 - 0.016), 0.048, 0.042, hub=m["galv"])
        box((0.012, 0.004, 0.04), (tail + 0.01, s * (w / 2 - 0.02), 0.05), m["rubber"], parent=root, bevel=False)
    cylinder(0.026, 0.07, (xf - 0.2, -(w / 2 - 0.03), 0.07), m["galv"], verts=12, rot=(0, math.radians(90), 0), parent=root)
    box((0.006, w - 0.02, 0.012), (tail, 0, 0.07), m["girder"], parent=root)
    for s in (-1, 1):
        box((0.005, 0.02, 0.012), (tail - 0.002, s * (w / 2 - 0.02), 0.088), m["car_paint_red"], parent=root, bevel=False)


def log_truck(m, x, y, rot=0.0, seed=0):
    """A logging truck heading +X: a team cab, a mesh headboard, bunks and
    stakes, loaded with long logs."""
    root = mdl._root(x, y, 0.0, rot)
    xf, tail = 0.31, -0.32
    x0 = _truck_cab(m, root, xf, m["team"])
    _truck_chassis(m, root, xf, tail, (-0.14, -0.24))
    mb = MeshBuilder("headboard")
    hb = x0 - 0.02
    for s in (-1, 1):
        beam(mb, (hb, s * 0.085, 0.09), (hb, s * 0.085, 0.31), 0.016, m["girder"])
    for zz in (0.1, 0.2, 0.3):
        beam(mb, (hb, -0.085, zz), (hb, 0.085, zz), 0.014, m["girder"])
    for k in range(7):
        beam(mb, (hb, -0.075 + 0.025 * k, 0.1), (hb, -0.075 + 0.025 * k, 0.3), 0.005, m["galv"])
    for bx in (-0.02, -0.18, -0.3):
        beam(mb, (bx, -0.1, 0.1), (bx, 0.1, 0.1), 0.024, m["girder"])
        for s in (-1, 1):
            beam(mb, (bx, s * 0.092, 0.09), (bx, s * 0.092, 0.27), 0.014, m["girder"])
    mb.finish(parent=root)
    rng = random.Random(seed)
    ends = tint(m["wood"], 1.4, warm=0.06)
    lx = (hb - 0.01 + tail - 0.03) / 2
    for level, count in enumerate((5, 4, 3)):
        r = 0.018
        for k in range(count):
            yy = (k - (count - 1) / 2) * 0.036
            z = 0.13 + level * 0.031
            ln = hb - tail - 0.02 - rng.uniform(0.0, 0.04)
            cx = lx - rng.uniform(0.0, 0.03)
            rr = r * rng.uniform(0.9, 1.08)
            cylinder(rr, ln, (cx, yy, z), m["bark"], verts=9, rot=(0, math.radians(90), 0), parent=root)
            cylinder(rr * 0.86, 0.006, (cx - ln / 2 - 0.002, yy, z), ends, verts=9, rot=(0, math.radians(90), 0), parent=root)
    return root


def dump_truck(m, x, y, rot=0.0, seed=0, load="ore"):
    """A tipper truck heading +X, cab and body in team colours, its body
    heaped with broken ore."""
    root = mdl._root(x, y, 0.0, rot)
    xf, tail = 0.29, -0.28
    x0 = _truck_cab(m, root, xf, m["team"])
    _truck_chassis(m, root, xf, tail, (-0.11, -0.2))
    body = m["team"]
    bx0, bx1 = tail - 0.01, x0 - 0.025
    bc = (bx0 + bx1) / 2
    ln = bx1 - bx0
    box((ln, 0.19, 0.02), (bc, 0, 0.11), body, parent=root)
    for s in (-1, 1):
        box((ln, 0.014, 0.13), (bc, s * 0.093, 0.18), body, parent=root)
        for k in range(5):
            box((0.014, 0.01, 0.13), (bx0 + 0.04 + k * (ln - 0.08) / 4, s * 0.102, 0.18), tint(body, 0.9), parent=root)
        box((ln + 0.01, 0.02, 0.014), (bc, s * 0.098, 0.245), m["girder"], parent=root)
    box((0.016, 0.2, 0.17), (bx1, 0, 0.19), body, parent=root)
    box((0.014, 0.19, 0.12), (bx0, 0, 0.17), tint(body, 0.9), parent=root)
    cylinder(0.014, 0.08, (bx1 - 0.02, 0, 0.09), m["galv"], verts=8, rot=(0, math.radians(70), 0), parent=root)
    mats_ = {"ore": (m["ore"], m["rock"], m["dark_stone"]), "coal": (m["coal"],)}[load]
    pile = sphere(0.16, (bc, 0, 0.2), mats_[0], scale=(1.25, 0.56, 0.42), subdiv=3, parent=root)
    lumpy(pile, strength=0.025, size=0.05, seed=seed)
    rng = random.Random(seed)
    for k in range(7):
        sphere(0.022, (bc + rng.uniform(-0.15, 0.15), rng.uniform(-0.06, 0.06), 0.25 + rng.uniform(0, 0.02)), mats_[k % len(mats_)], subdiv=1, smooth=False, parent=root)
    return root


def grain_truck(m, x, y, rot=0.0):
    """A grain truck heading +X: team cab, a high galvanized grain body with
    its tarp rolled back over a load of grain."""
    root = mdl._root(x, y, 0.0, rot)
    xf, tail = 0.3, -0.31
    x0 = _truck_cab(m, root, xf, m["team"])
    _truck_chassis(m, root, xf, tail, (-0.13, -0.23))
    bx0, bx1 = tail - 0.005, x0 - 0.025
    bc, ln = (bx0 + bx1) / 2, bx1 - bx0
    mb = MeshBuilder("grain_body")
    mb.box((bc, 0, 0.105), (ln, 0.19, 0.02), m["galv"])
    for s in (-1, 1):
        y0 = s * 0.095
        sheet(mb, (bx0, y0, 0.115), (ln, 0, 0), (0, 0, 0.15), m["galv"], out=(0, s, 0), pitch=0.05, rib=0.006, thick=0.008)
        mb.box((bc, y0 + s * 0.008, 0.268), (ln + 0.01, 0.014, 0.012), m["girder"])
    for xx in (bx0, bx1):
        mb.box((xx, 0, 0.19), (0.014, 0.2, 0.16), m["galv"])
    for k in range(4):
        beam(mb, (bx0 + 0.05 + k * (ln - 0.1) / 3, -0.1, 0.275), (bx0 + 0.05 + k * (ln - 0.1) / 3, 0.1, 0.275), 0.008, m["girder"])
    mb.finish(parent=root)
    cylinder(0.022, 0.2, (bx1 - 0.04, 0.0, 0.28), m["canvas"], verts=12, rot=(math.radians(90), 0, 0), parent=root)
    pile = sphere(0.15, (bc - 0.02, 0, 0.22), m["grain"], scale=(1.45, 0.62, 0.36), subdiv=3, parent=root)
    lumpy(pile, strength=0.012, size=0.06, seed=3)
    return root


def forklift(m, x, y, rot=0.0, load=True, seed=0):
    """A forklift in team colours heading +X (forks forward), carrying a
    package of boards."""
    root = mdl._root(x, y, 0.0, rot)
    body, dark = m["team"], m["girder"]
    for s in (-1, 1):
        _wheel(m, root, 0.055, s * 0.062, 0.04, 0.03, hub=m["galv"])
        _wheel(m, root, -0.075, s * 0.058, 0.032, 0.026, hub=m["galv"])
    box((0.18, 0.12, 0.07), (-0.005, 0, 0.075), body, parent=root)
    box((0.06, 0.13, 0.11), (-0.105, 0, 0.09), dark, parent=root)
    box((0.03, 0.1, 0.012), (0.075, 0, 0.115), body, parent=root)
    box((0.05, 0.06, 0.02), (-0.035, 0, 0.12), m["rubber"], parent=root)
    box((0.012, 0.06, 0.06), (-0.06, 0, 0.155), m["rubber"], parent=root)
    cylinder(0.004, 0.06, (0.03, 0, 0.14), dark, verts=6, rot=(0, -0.5, 0), parent=root)
    ring(0.016, 0.003, (0.016, 0, 0.17), m["rubber"], rot=(0, -0.5, 0), parent=root, segments=12)
    mb = MeshBuilder("guard")
    for gx in (-0.07, 0.06):
        for s in (-1, 1):
            beam(mb, (gx, s * 0.055, 0.11), (gx + 0.01, s * 0.055, 0.29), 0.01, dark)
    for s in (-1, 1):
        beam(mb, (-0.075, s * 0.055, 0.29), (0.075, s * 0.055, 0.29), 0.012, dark)
    for k in range(4):
        beam(mb, (-0.07 + k * 0.045, -0.06, 0.29), (-0.07 + k * 0.045, 0.06, 0.29), 0.007, dark)
    for s in (-1, 1):
        beam(mb, (0.1, s * 0.04, 0.02), (0.1, s * 0.04, 0.33), 0.016, dark)
    beam(mb, (0.1, -0.045, 0.33), (0.1, 0.045, 0.33), 0.014, dark)
    beam(mb, (0.11, -0.05, 0.08), (0.11, 0.05, 0.08), 0.014, dark)
    beam(mb, (0.11, -0.05, 0.13), (0.11, 0.05, 0.13), 0.01, dark)
    for s in (-1, 1):
        beam(mb, (0.115, s * 0.03, 0.06), (0.115, s * 0.03, 0.14), 0.01, m["steel"])
        beam(mb, (0.115, s * 0.03, 0.06), (0.27, s * 0.03, 0.06), 0.012, m["steel"], h=0.006)
    mb.finish(parent=root)
    sphere(0.009, (-0.05, 0.03, 0.302), m["hazard"], parent=root)
    if load:
        pack = lumber_pack(m, 0.0, 0.0, 0.0, 0.0, length=0.36, width=0.15, layers=3, seed=seed)
        pack.parent = root
        pack.location = (0.195, 0, 0.034)
        pack.rotation_euler = (0, 0, math.pi / 2)
    return root


# Machines and structures ---------------------------------------------------------


def poly_tank(m, x, y, r=0.16, h=0.26):
    """A moulded water tank in team colours on a gravel pad: ribbed sides,
    a domed lid with its hatch, a tap and a coiled hose at its foot."""
    cylinder(r + 0.04, 0.03, (x, y, 0.015), m["concrete"], verts=28)
    body = m["team"]
    cylinder(r, h, (x, y, 0.03 + h / 2), body, verts=28)
    for k in range(1, 5):
        ring(r + 0.002, 0.006, (x, y, 0.03 + h * k / 5), body, segments=28)
    sphere(r, (x, y, 0.03 + h), body, scale=(1.0, 1.0, 0.22), subdiv=3)
    cylinder(0.05, 0.022, (x + 0.04, y + 0.04, 0.03 + h + 0.035), m["clad_dark"], verts=16)
    a = math.radians(225)
    c, sn = math.cos(a), math.sin(a)
    cylinder(0.012, 0.05, (x + (r + 0.02) * c, y + (r + 0.02) * sn, 0.07), m["galv"], verts=8, rot=(math.radians(90), 0, a + math.pi / 2))
    box((0.02, 0.012, 0.012), (x + (r + 0.045) * c, y + (r + 0.045) * sn, 0.085), m["car_paint_red"], rot=(0, 0, a))
    ring(0.07, 0.008, (x + (r + 0.1) * math.cos(a + 0.5), y + (r + 0.1) * math.sin(a + 0.5), 0.01), m["belt"], segments=18)
    ring(0.055, 0.008, (x + (r + 0.1) * math.cos(a + 0.5), y + (r + 0.1) * math.sin(a + 0.5), 0.022), m["belt"], segments=18)


def round_bale(m, x, y, z=0.0, r=0.08, length=0.12, rot=0.0, seed=0):
    """A round bale of straw lying on its side (axis along local Y), its
    rolled end faces showing."""
    root = mdl._root(x, y, z, rot)
    straw = m["straw"]
    bale = cylinder(r, length, (0, 0, r), straw, verts=18, rot=(math.radians(90), 0, 0), parent=root)
    lumpy(bale, strength=0.006, size=0.03, seed=seed)
    for s in (-1, 1):
        for k, rr in enumerate((r * 0.7, r * 0.42, r * 0.16)):
            ring(rr, 0.004, (0, s * (length / 2 + 0.001), r), tint(straw, 0.8 - 0.05 * k), rot=(math.radians(90), 0, 0), parent=root, segments=16)
        ring(r - 0.004, 0.005, (0, s * (length / 2 - 0.012), r), m["canvas"], rot=(math.radians(90), 0, 0), parent=root, segments=20)
    return root


def _clear_crops(names_before, spots):
    """Remove the crop parts rooted inside `spots` ((x, y, r) circles or
    (x0, x1, y0, y1) rectangles), where the yard's things stand: each part
    is a separate piece of the crop mesh, judged by its lowest point."""
    import bmesh

    def inside(x, y):
        for s in spots:
            if len(s) == 3 and (x - s[0]) ** 2 + (y - s[1]) ** 2 < s[2] ** 2:
                return True
            if len(s) == 4 and s[0] <= x <= s[1] and s[2] <= y <= s[3]:
                return True
        return False

    lo_x = min((s[0] - s[2]) if len(s) == 3 else s[0] for s in spots) - 0.1
    hi_x = max((s[0] + s[2]) if len(s) == 3 else s[1] for s in spots) + 0.1
    lo_y = min((s[1] - s[2]) if len(s) == 3 else s[2] for s in spots) - 0.1
    hi_y = max((s[1] + s[2]) if len(s) == 3 else s[3] for s in spots) + 0.1
    for obj in [o for o in bpy.data.objects if o.name not in names_before and o.name.startswith("wheat")]:
        bm = bmesh.new()
        bm.from_mesh(obj.data)
        bm.verts.index_update()
        seen, doomed = set(), []
        for v in bm.verts:
            if v.index in seen or not (lo_x < v.co.x < hi_x and lo_y < v.co.y < hi_y):
                continue
            island, stack = [], [v]
            seen.add(v.index)
            while stack:
                q = stack.pop()
                island.append(q)
                for e in q.link_edges:
                    o = e.other_vert(q)
                    if o.index not in seen:
                        seen.add(o.index)
                        stack.append(o)
            low = min(island, key=lambda q: q.co.z)
            if inside(low.co.x, low.co.y):
                doomed += island
        if doomed:
            bmesh.ops.delete(bm, geom=doomed, context="VERTS")
        bm.to_mesh(obj.data)
        bm.free()


def headframe(m, mb, cx, cy, h, base=0.2, top=0.12, levels=5):
    """A steel lattice headframe over a shaft: four legs tapering from
    `base` to `top` (half widths), ringed by girts with X-bracing."""

    def leg(sx, sy, t):
        half = base + (top - base) * t
        return Vector((cx + sx * half, cy + sy * half, h * t))

    mat = m["girder"]
    for sx in (-1, 1):
        for sy in (-1, 1):
            beam(mb, leg(sx, sy, 0), leg(sx, sy, 1), 0.034, mat)
    order = ((-1, -1), (1, -1), (1, 1), (-1, 1))
    for i in range(levels + 1):
        t = i / levels
        cs = [leg(sx, sy, t) for sx, sy in order]
        for k in range(4):
            beam(mb, cs[k], cs[(k + 1) % 4], 0.02, mat)
        if i < levels:
            ns = [leg(sx, sy, (i + 1) / levels) for sx, sy in order]
            for k in range(4):
                beam(mb, cs[k], ns[(k + 1) % 4], 0.01, mat)
                beam(mb, cs[(k + 1) % 4], ns[k], 0.01, mat)


def sheave(m, x, y, z, r, team=True):
    """A sheave wheel turning about Y: grooved rim, spokes and hub."""
    rim = m["team"] if team else m["girder"]
    rot = (math.radians(90), 0, 0)
    for dy in (-0.012, 0.012):
        ring(r, 0.009, (x, y + dy, z), rim, rot=rot, segments=28)
    mb = MeshBuilder("spokes")
    for k in range(8):
        a = math.pi * k / 4
        beam(mb, (x, y, z), (x + r * math.cos(a), y, z + r * math.sin(a)), 0.008, rim)
    mb.finish()
    cylinder(0.025, 0.05, (x, y, z), m["girder"], verts=12, rot=rot)


def conveyor(m, a, b, width=0.1, load=None, legs=(0.5,), seed=0, hood=False):
    """An inclined belt conveyor from a to b: channel stringers, the belt,
    rollers, trestle legs and whatever it carries."""
    a, b = Vector(a), Vector(b)
    d = (b - a).normalized()
    side = d.cross(Vector((0, 0, 1))).normalized()
    up = side.cross(d).normalized()
    mb = MeshBuilder("conveyor")
    for s in (-1, 1):
        beam(mb, a + side * s * width / 2, b + side * s * width / 2, 0.016, m["girder"], h=0.04)
    beam(mb, a + up * 0.018, b + up * 0.018, width * 0.84, m["belt"], h=0.008)
    ln = (b - a).length
    for k in range(int(ln / 0.08)):
        p = a + d * (0.04 + k * 0.08) - up * 0.004
        beam(mb, p - side * width * 0.46, p + side * width * 0.46, 0.012, m["galv"])
    for t in legs:
        p = a.lerp(b, t)
        for s in (-1, 1):
            q = p + side * s * width / 2
            beam(mb, Vector((q.x, q.y, 0.0)), q - up * 0.02, 0.016, m["girder"])
        beam(mb, Vector((p.x, p.y, 0.06)) - side * width / 2, Vector((p.x, p.y, max(0.07, p.z - 0.04))) + side * width / 2, 0.008, m["girder"])
    if hood:
        for k in range(int(ln / 0.1)):
            p0 = a + d * (k * 0.1 + 0.01)
            sheet(mb, p0 - side * width * 0.56 + up * 0.03, side * width * 1.12, d * 0.085, m["galv"], out=up, pitch=0.03, rib=0.004, thick=0.006)
    mb.finish()
    if load:
        rng = random.Random(seed)
        lmats = load if isinstance(load, (list, tuple)) else (load,)
        lm = MeshBuilder("belt_load")
        for k in range(int(ln / 0.045)):
            p = a + d * (0.03 + k * 0.045 + rng.uniform(-0.01, 0.01)) + up * 0.03 + side * rng.uniform(-0.025, 0.025)
            s = rng.uniform(0.016, 0.028)
            lm.box(p, (s, s * 0.9, s * 0.7), rng.choice(lmats), rot=(rng.uniform(0, 1), rng.uniform(0, 1), rng.uniform(0, 3)))
        lm.finish()


def clad_shed(m, x0, x1, y0, y1, z1, mat, holes_front=(), holes_left=(), core=None):
    """A box building clad in ribbed sheeting on its camera sides: a solid
    core with sheeting on the -Y face (holes_front, u along X) and the -X
    face (holes_left, u along Y). Returns the walls and the builder."""
    box((x1 - x0 - 0.02, y1 - y0 - 0.02, z1), ((x0 + x1) / 2, (y0 + y1) / 2, z1 / 2), core or tint(mat, 0.75), bevel=False)
    front, left = Wall("-y", y0), Wall("-x", x0)
    mb = MeshBuilder("cladding")
    clad(mb, front, x0, x1, 0.0, z1, mat, holes=holes_front)
    clad(mb, left, y0, y1, 0.0, z1, mat, holes=holes_left)
    for (xx, yy) in ((x0, y0), (x1, y0), (x0, y1)):
        mb.box((xx, yy, z1 / 2), (0.04, 0.04, z1), tint(mat, 0.85))
    mb.box(((x0 + x1) / 2, y0 - 0.006, 0.03), (x1 - x0 + 0.04, 0.02, 0.06), m["concrete"])
    mb.box((x0 - 0.006, (y0 + y1) / 2, 0.03), (0.02, y1 - y0 + 0.04, 0.06), m["concrete"])
    return front, left, mb


def _recess(mb, wall, u, w, h, m, depth=0.06, inner=None, z0=0.0):
    """A doorway's dark inside: a box set into the wall face."""
    wall.mbox(mb, u, z0 + h / 2, w, h, 0.012, inner or m["window"], out=-0.01)


# Buildings ----------------------------------------------------------------------


def farm(stage="ripe"):
    """The plain farm's wheat field at one stage of its season, unchanged,
    with a modern farmstead kept knee-high round its edges (the game draws
    a farm under everything that stands): a team water tank and a row of
    round straw bales in the back corner, a team tractor on the headland,
    a wire fence, a galvanized gate standing open and the farm's sign at the
    front corner."""
    m = mats()
    h = mdl.FARM_HALF
    e = h - 0.05
    mdl.dirt_patch(h, h, seed=11, mat=m["gravel"])
    box((2 * h - 0.1, 2 * h - 0.1, 0.04), (0, 0, 0.02), m["soil"])
    soil = fields.soil_material("field_soil", (0.25, 0.18, 0.11), (0.13, 0.09, 0.055))
    stooks = ((-0.85, -0.7), (0.05, 0.05), (0.95, 0.8), (-0.2, 1.05), (1.05, -0.3), (-1.05, 0.0), (0.4, -0.55), (0.6, 0.35))
    before = {o.name for o in bpy.data.objects}
    tank = (1.13, 1.13)
    tractor_at = (1.07, -1.18)
    if stage == fields.PIGS:
        yard = ((0.14, 1.42, 0.86, 1.42), (tractor_at[0] - 0.32, 1.42, -1.42, tractor_at[1] + 0.2))
        fields.pig_pen(-h + 0.12, h - 0.12, -h + 0.16, h - 0.14, seed=11, clear=yard)
    else:
        fields.wheat_field(stage, -h + 0.12, h - 0.12, -h + 0.16, h - 0.14, seed=11, soil=soil, stooks=stooks)
    if stage not in ("tilled", fields.PIGS):
        _clear_crops(
            before,
            (
                (tank[0], tank[1], 0.25),
                (0.14, 0.88, 1.15, 1.38),
                (tractor_at[0] - 0.29, tractor_at[0] + 0.3, tractor_at[1] - 0.2, tractor_at[1] + 0.17),
            ),
        )
    # The back corner: a water tank on its pad and the straw baled.
    poly_tank(m, tank[0], tank[1])
    for k, bx in enumerate((0.25, 0.42, 0.59, 0.76)):
        round_bale(m, bx, 1.27, z=0.04, seed=k)
    round_bale(m, 0.335, 1.27, z=0.04 + 0.135, seed=7)
    # The tractor parked on the headland by the front fence.
    tractor(m, tractor_at[0], tractor_at[1], z=0.045, rot=math.pi)
    # Wire fence round the plot, a galvanized gate standing open at the front.
    wire_fence(m, (-e, -e), (-e, e))
    wire_fence(m, (-e, e), (e, e))
    wire_fence(m, (e, e), (e, -e))
    wire_fence(m, (-e, -e), (-0.22, -e))
    wire_fence(m, (0.22, -e), (e, -e))
    for gx in (-0.22, 0.22):
        cylinder(0.022, 0.34, (gx, -e, 0.17), m["galv"], verts=10)
        cylinder(0.026, 0.012, (gx, -e, 0.345), m["galv"], verts=10)
    gate = mdl._root(-0.21, -e, 0.0, math.radians(70))
    gmb = MeshBuilder("gate")
    for zz in (0.07, 0.13, 0.19, 0.25, 0.31):
        beam(gmb, (0.0, 0, zz), (0.42, 0, zz), 0.012 if zz in (0.07, 0.31) else 0.008, m["galv"])
    for gx in (0.0, 0.42):
        beam(gmb, (gx, 0, 0.06), (gx, 0, 0.32), 0.014, m["galv"])
    beam(gmb, (0.02, 0, 0.08), (0.4, 0, 0.3), 0.01, m["galv"])
    gmb.finish(parent=gate)
    # The farm's sign at the front corner, the only thing standing tall.
    yard_sign(m, -e + 0.1, -e + 0.1, rot=math.radians(-45), w=0.3, h=0.15, post=0.64)


def lumber_camp():
    """A modern sawmill yard: an open steel-framed shed over a band saw
    headrig, a deck of logs, a team logging truck loaded at the front,
    packages of sawn timber and the sawdust blown out onto a heap."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=12, mat=m["gravel"])
    # The shed: steel portal frames under a mono-pitch roof, high at the
    # front, sheeted on its back and right-hand side, open to the yard.
    x0, x1, y0, y1 = -0.08, 0.9, 0.12, 0.9
    zf, zb = 0.66, 0.54
    box((x1 - x0 + 0.06, y1 - y0 + 0.06, 0.04), ((x0 + x1) / 2, (y0 + y1) / 2, 0.02), m["concrete"])
    mb = MeshBuilder("shed")
    for xx in (x0, (x0 + x1) / 2, x1):
        beam(mb, (xx, y0, 0.04), (xx, y0, zf), 0.04, m["girder"], h=0.03)
        beam(mb, (xx, y1, 0.04), (xx, y1, zb), 0.04, m["girder"], h=0.03)
        beam(mb, (xx, y0 - 0.06, zf + 0.02), (xx, y1 + 0.04, zb + 0.02), 0.03, m["girder"], h=0.04)
        beam(mb, (xx, y0, zf - 0.14), (xx, y0 + 0.14, zf - 0.01), 0.018, m["girder"])
    for t in (0.0, 0.25, 0.5, 0.75, 1.0):
        yy = y0 - 0.06 + (y1 + 0.04 - y0 + 0.06) * t
        zz = zf + 0.02 + (zb - zf) * t + 0.03
        beam(mb, (x0 - 0.05, yy, zz), (x1 + 0.05, yy, zz), 0.02, m["galv"])
    sheet(mb, (x0 - 0.06, y0 - 0.1, zf + 0.06), (x1 - x0 + 0.12, 0, 0), (0, y1 - y0 + 0.16, zb - zf), m["galv"], pitch=0.05)
    mb.box(((x0 + x1) / 2, y0 - 0.105, zf + 0.04), (x1 - x0 + 0.13, 0.016, 0.06), m["galv"])
    back = Wall("+y", y1)
    side = Wall("+x", x1)
    clad(mb, back, x0, x1, 0.04, zb, m["clad"])
    clad(mb, side, y0, y1, 0.04, zf - 0.02, m["clad"])
    mb.finish()
    fascia = Wall("-y", y0 - 0.11)
    fascia.box((x0 + x1) / 2 + 0.2, zf + 0.04, 0.36, 0.05, 0.012, m["team"], bevel=False)
    # The headrig: a band saw in its housing, a carriage on rails with a
    # log dogged on it, the operator's glass booth.
    sx, sy = 0.5, 0.58
    hb = MeshBuilder("headrig")
    for yy in (0.36, 0.44):
        beam(hb, (x0 + 0.02, yy, 0.05), (x1 - 0.02, yy, 0.05), 0.016, m["steel"], h=0.02)
    hb.box((sx + 0.02, sy + 0.06, 0.3), (0.06, 0.06, 0.52), m["clad"])
    hb.box((sx + 0.02, sy, 0.045), (0.16, 0.2, 0.05), m["concrete"])
    hb.finish()
    for zz in (0.16, 0.48):
        cylinder(0.09, 0.07, (sx, sy, zz), m["clad"], verts=24, rot=(0, math.radians(90), 0))
        cylinder(0.05, 0.075, (sx, sy, zz), tint(m["clad"], 0.8), verts=16, rot=(0, math.radians(90), 0))
    box((0.006, 0.02, 0.36), (sx - 0.02, sy - 0.08, 0.32), m["steel"], bevel=False)
    box((0.07, 0.03, 0.42), (sx, sy - 0.1, 0.3), m["hazard"])
    cx = 0.2
    box((0.36, 0.13, 0.05), (cx, 0.4, 0.09), m["girder"])
    for k in range(3):
        box((0.03, 0.05, 0.1), (cx - 0.14 + k * 0.14, 0.45, 0.16), m["steel"])
    cylinder(0.07, 0.42, (cx, 0.4, 0.19), m["bark"], verts=12, rot=(0, math.radians(90), 0))
    cylinder(0.062, 0.008, (cx - 0.212, 0.4, 0.19), tint(m["wood"], 1.4, warm=0.06), verts=12, rot=(0, math.radians(90), 0))
    box((0.16, 0.14, 0.2), (0.76, 0.24, 0.17), m["curtain"])
    box((0.18, 0.16, 0.025), (0.76, 0.24, 0.285), m["clad_light"])
    box((0.18, 0.16, 0.07), (0.76, 0.24, 0.035), m["clad_light"])
    # Sawdust blown from the saw down a pipe onto a heap in the yard.
    heap(m, -0.12, -0.02, 0.17, m["sawdust"], seed=4, squash=0.6)
    pmb = MeshBuilder("blower")
    duct(pmb, [(sx - 0.02, sy + 0.1, 0.2), (sx - 0.02, sy + 0.1, 0.5), (0.02, 0.3, 0.5), (-0.1, 0.02, 0.28)], 0.022, m["galv"])
    pmb.finish()
    # The log deck along the left: logs on steel skids, cut ends to the front.
    for yy in (-0.05, 0.62):
        box((0.62, 0.04, 0.03), (-0.62, yy, 0.015), m["girder"])
    mdl._log_stack(m, -0.62, 0.3, rows=(4, 3, 2), length=0.78, r=0.075, rot=math.pi / 2)
    # Sawn timber stacked for collection.
    lumber_pack(m, 0.62, -0.3, rot=0.0, length=0.5, width=0.24, layers=5, seed=1)
    lumber_pack(m, 0.62, -0.3, z=0.178, rot=0.0, length=0.48, width=0.22, layers=3, seed=2)
    # The log truck waiting at the front.
    log_truck(m, 0.08, -0.7, rot=math.pi, seed=3)
    drum(m, -0.84, -0.28)
    drum(m, -0.76, -0.36, mat=m["car_paint_red"])
    _offcuts(m, -0.5, -0.62, seed=6)


def mine():
    """A modern pithead: a steel lattice headframe with team sheave wheels
    over the shaft, its ropes running down to a winder house of ribbed
    sheeting, a conveyor up to an ore bin, a team tipper truck waiting by it
    and the waste rock tipped in the corner."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=13, mat=m["gravel"])
    hx, hy, hh = -0.36, 0.06, 1.38
    # Waste rock heap at the back left.
    heap(m, -0.68, 0.64, 0.27, m["spoil"], seed=5, squash=0.75, chunks=(m["dark_stone"], m["spoil"], m["rock"]), chunk_r=0.045)
    # Shaft collar, headframe, sheave deck.
    box((0.56, 0.56, 0.08), (hx, hy, 0.04), m["concrete"])
    mb = MeshBuilder("headframe")
    headframe(m, mb, hx, hy, hh, base=0.22, top=0.13, levels=5)
    top = 0.13
    mb.box((hx, hy, hh + 0.015), (0.34, 0.34, 0.03), m["girder"])
    for (a, b) in (((-1, -1), (1, -1)), ((-1, -1), (-1, 1)), ((1, 1), (1, -1)), ((1, 1), (-1, 1))):
        pa = Vector((hx + a[0] * 0.16, hy + a[1] * 0.16, hh + 0.12))
        pb = Vector((hx + b[0] * 0.16, hy + b[1] * 0.16, hh + 0.12))
        beam(mb, pa, pb, 0.008, m["hazard"])
    for sx in (-1, 1):
        for sy in (-1, 1):
            beam(mb, (hx + sx * 0.16, hy + sy * 0.16, hh + 0.03), (hx + sx * 0.16, hy + sy * 0.16, hh + 0.125), 0.008, m["hazard"])
    # Back legs raking down toward the winder house.
    land = 0.18
    for sy in (-1, 1):
        beam(mb, (hx + top, hy + sy * top, hh), (land, hy + sy * 0.2, 0.0), 0.036, m["girder"])
    for t in (0.3, 0.6):
        p = Vector((hx + top, hy, hh)).lerp(Vector((land, hy, 0.0)), t)
        q = Vector((hx + top, hy, hh)).lerp(Vector((land, hy, 0.0)), t + 0.3)
        wa, wb = top + (0.2 - top) * t, top + (0.2 - top) * (t + 0.3)
        beam(mb, (p.x, hy - wa, p.z), (p.x, hy + wa, p.z), 0.016, m["girder"])
        beam(mb, (p.x, hy - wa, p.z), (q.x, hy + wb, q.z), 0.01, m["girder"])
        beam(mb, (p.x, hy + wa, p.z), (q.x, hy - wb, q.z), 0.01, m["girder"])
    for sy in (-1, 1):
        mb.box((land, hy + sy * 0.2, 0.03), (0.08, 0.08, 0.06), m["concrete"])
    # The cage at the bank, inside the legs.
    mb.box((hx, hy, 0.25), (0.16, 0.14, 0.32), m["galv"])
    for k in range(5):
        mb.box((hx - 0.081, hy - 0.056 + k * 0.028, 0.25), (0.006, 0.006, 0.3), m["girder"])
    mb.finish()
    # Sheave wheels on the deck; ropes down the shaft and back to the winder.
    rz = hh + 0.09
    rope = MeshBuilder("ropes")
    house_x = 0.3
    for k, sy in enumerate((-0.07, 0.07)):
        sheave(m, hx, hy + sy, rz, 0.12)
        rope.tube([(hx + 0.115, hy + sy, rz + 0.035), (house_x, hy + sy * 1.4, 0.5)], 0.0045, m["iron"], sides=5)
        rope.tube([(hx - 0.12, hy + sy, rz), (hx - 0.12, hy + sy, 0.42)], 0.0045, m["iron"], sides=5)
    rope.finish()
    # The winder house: ribbed sheeting, a low gable along X, the rope
    # openings in its end wall, windows and a door on the yard side.
    x0, x1, y0, y1, z1 = house_x, 0.95, -0.2, 0.62, 0.48
    front, left, cmb = clad_shed(
        m,
        x0,
        x1,
        y0,
        y1,
        z1,
        m["clad"],
        holes_front=((0.42, 0.56, 0.0, 0.3), (0.64, 0.92, 0.28, 0.4)),
        holes_left=((-0.04, 0.24, 0.26, 0.38),),
    )
    gable_core(cmb, x0 + 0.01, x1 - 0.01, y0 + 0.01, y1 - 0.01, z1, 0.14, tint(m["clad"], 0.75))
    clad_gable(cmb, left, y0, y1, z1, 0.14, m["clad"])
    ribbed_gable(cmb, x0, x1, y0, y1, z1, 0.14, m["galv"], cap=m["galv"])
    _recess(cmb, front, 0.49, 0.14, 0.3, m)
    window(cmb, front, 0.71, 0.34, 0.13, 0.11, m, lit=True)
    window(cmb, front, 0.85, 0.34, 0.13, 0.11, m)
    for u in (0.03, 0.17):
        window(cmb, left, u, 0.32, 0.13, 0.11, m)
    cmb.finish()
    plate_sign(m, front, 0.78, 0.18, 0.22, 0.07)
    box((0.012, 0.16, 0.08), (x0 - 0.02, hy, 0.5), m["window"], bevel=False)
    # Electrical gear beside the house: a transformer behind a fence.
    box((0.14, 0.1, 0.16), (0.82, 0.78, 0.08), m["clad_dark"])
    # The ore bin at the right corner, fed by a conveyor from the shaft.
    bx, by = 0.62, -0.58
    bmb = MeshBuilder("ore_bin")
    for sx in (-1, 1):
        for sy in (-1, 1):
            beam(bmb, (bx + sx * 0.14, by + sy * 0.12, 0.0), (bx + sx * 0.14, by + sy * 0.12, 0.62), 0.024, m["girder"])
        beam(bmb, (bx + sx * 0.14, by - 0.12, 0.08), (bx + sx * 0.14, by + 0.12, 0.3), 0.01, m["girder"])
    for sy in (-1, 1):
        beam(bmb, (bx - 0.14, by + sy * 0.12, 0.08), (bx + 0.14, by + sy * 0.12, 0.3), 0.01, m["girder"])
    bmb.box((bx, by, 0.5), (0.3, 0.26, 0.22), m["clad_dark"])
    clad(bmb, Wall("-y", by - 0.13), bx - 0.15, bx + 0.15, 0.39, 0.61, m["clad_dark"], pitch=0.05)
    clad(bmb, Wall("-x", bx - 0.15), by - 0.13, by + 0.13, 0.39, 0.61, m["clad_dark"], pitch=0.05)
    bmb.box((bx, by, 0.625), (0.32, 0.28, 0.02), m["galv"])
    bmb.finish()
    cylinder(0.04, 0.14, (bx, by, 0.32), m["clad_dark"], verts=4, radius_top=0.19, rot=(0, 0, math.pi / 4))
    box((0.06, 0.06, 0.06), (bx, by, 0.22), m["hazard"])
    conveyor(m, (hx + 0.12, hy - 0.16, 0.3), (bx - 0.08, by + 0.02, 0.68), width=0.09, load=(m["ore"], m["rock"]), legs=(0.45,), seed=7, hood=True)
    # A tipper truck waiting to be loaded.
    dump_truck(m, -0.25, -0.72, rot=0.0, seed=9)
    # Odds and ends in the front corner: a cable reel, drums, a light.
    cylinder(0.09, 0.07, (-0.85, -0.2, 0.09), m["wood"], verts=18, rot=(math.radians(90), 0, 0))
    cylinder(0.06, 0.072, (-0.85, -0.2, 0.09), m["rubber"], verts=18, rot=(math.radians(90), 0, 0))
    drum(m, -0.8, -0.5)
    drum(m, -0.72, -0.58, mat=m["hazard"])
    modern.street_light(m, 0.9, -0.12, h=0.78, turn=math.radians(200))
    modern.bollard(m, 0.2, -0.88)
    modern.bollard(m, 0.36, -0.88)


def concrete_silo(m, x, y, r, h):
    """A slip-formed concrete silo with faint form lines, a cornice, a low
    cone roof, a hatch and a guard rail round its top."""
    cylinder(r, h, (x, y, h / 2), m["concrete"], verts=40)
    for k in range(1, int(h / 0.16) + 1):
        ring(r + 0.001, 0.0022, (x, y, k * 0.16), tint(m["concrete"], 0.85), segments=40)
    cylinder(r + 0.012, 0.03, (x, y, h - 0.015), m["concrete"], verts=40)
    cylinder(r + 0.005, 0.045, (x, y, h + 0.02), tint(m["concrete"], 1.08), verts=40, radius_top=0.06)
    box((0.06, 0.06, 0.03), (x + r * 0.35, y - r * 0.35, h + 0.035), m["galv"])
    mb = MeshBuilder("rail")
    pts = [(x + (r - 0.012) * math.cos(2 * math.pi * i / 24), y + (r - 0.012) * math.sin(2 * math.pi * i / 24), h + 0.09) for i in range(25)]
    mb.tube(pts, 0.004, m["galv"], sides=4)
    for i in range(0, 24, 2):
        a = 2 * math.pi * i / 24
        beam(mb, (x + (r - 0.012) * math.cos(a), y + (r - 0.012) * math.sin(a), h), (x + (r - 0.012) * math.cos(a), y + (r - 0.012) * math.sin(a), h + 0.09), 0.006, m["galv"])
    mb.finish()


def granary():
    """A grain elevator: four slip-formed concrete silos, a tall concrete
    elevator tower under a head house of ribbed sheeting, spouts from it to
    every silo, a team grain truck tipping into the receiving pit, and a
    small scale house by the gate."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=51, mat=m["asphalt"])
    r, sh = 0.205, 1.22
    silos = [(0.15, 0.15), (0.56, 0.15), (0.15, 0.56), (0.56, 0.56)]
    for x, y in silos:
        concrete_silo(m, x, y, r, sh)
    # A catwalk across the silo tops.
    cw = MeshBuilder("catwalk")
    for y in (0.15, 0.56):
        cw.box((0.4, y, sh + 0.045), (0.82, 0.08, 0.012), m["galv"])
    cw.box((0.355, 0.355, sh + 0.045), (0.08, 0.5, 0.012), m["galv"])
    cw.finish()
    # The tower: concrete up to the head house, a column of small windows
    # on its front, the elevator leg casings up its face and a caged ladder.
    tx0, tx1, ty0, ty1, th = -0.52, -0.12, 0.18, 0.62, 1.5
    box((tx1 - tx0, ty1 - ty0, th), ((tx0 + tx1) / 2, (ty0 + ty1) / 2, th / 2), m["concrete"])
    tf, tl = Wall("-y", ty0), Wall("-x", tx0)
    wmb = MeshBuilder("tower_detail")
    for k in range(5):
        z = 0.34 + k * 0.24
        tl.mbox(wmb, 0.4, z, 0.07, 0.09, 0.01, m["lit"] if k == 2 else m["curtain"], out=-0.003)
        tl.mbox(wmb, 0.4, z, 0.085, 0.105, 0.006, m["mullion"], out=-0.004)
        tf.mbox(wmb, -0.2, z + 0.12, 0.07, 0.09, 0.01, m["curtain"], out=-0.003)
        tf.mbox(wmb, -0.2, z + 0.12, 0.085, 0.105, 0.006, m["mullion"], out=-0.004)
    for k in range(1, 9):
        tf.mbox(wmb, (tx0 + tx1) / 2, k * 0.17, tx1 - tx0, 0.006, 0.004, tint(m["concrete"], 0.85), out=0.0)
        tl.mbox(wmb, (ty0 + ty1) / 2, k * 0.17, ty1 - ty0, 0.006, 0.004, tint(m["concrete"], 0.85), out=0.0)
    for u in (-0.43, -0.35):
        tf.mbox(wmb, u, 0.8, 0.06, 1.5, 0.05, m["galv"], out=0.0)
    for s in (-1, 1):
        beam(wmb, (tx0 - 0.03, 0.26 + s * 0.025, 0.05), (tx0 - 0.03, 0.26 + s * 0.025, th + 0.02), 0.008, m["galv"])
    for k in range(int(th / 0.04)):
        beam(wmb, (tx0 - 0.03, 0.235, 0.07 + k * 0.04), (tx0 - 0.03, 0.285, 0.07 + k * 0.04), 0.005, m["galv"])
    wmb.finish()
    # The head house on top: ribbed sheeting, a team sign, a flat roof.
    hx0, hx1, hy0, hy1, hz0, hz1 = -0.56, -0.06, 0.14, 0.66, th, 1.8
    box((hx1 - hx0 - 0.02, hy1 - hy0 - 0.02, hz1 - hz0), ((hx0 + hx1) / 2, (hy0 + hy1) / 2, (hz0 + hz1) / 2), tint(m["clad"], 0.75), bevel=False)
    hf, hl = Wall("-y", hy0), Wall("-x", hx0)
    hmb = MeshBuilder("head_house")
    clad(hmb, hf, hx0, hx1, hz0, hz1, m["clad"])
    clad(hmb, hl, hy0, hy1, hz0, hz1, m["clad"])
    hmb.box(((hx0 + hx1) / 2, (hy0 + hy1) / 2, hz1 + 0.015), (hx1 - hx0 + 0.04, hy1 - hy0 + 0.04, 0.03), m["galv"])
    hmb.box(((hx0 + hx1) / 2, (hy0 + hy1) / 2, hz0 - 0.01), (hx1 - hx0 + 0.04, hy1 - hy0 + 0.04, 0.03), m["concrete"])
    window(hmb, hl, 0.53, 1.6, 0.12, 0.08, m)
    hmb.finish()
    plate_sign(m, hf, (hx0 + hx1) / 2, 1.68, 0.4, 0.1)
    plate_sign(m, hl, 0.3, 1.71, 0.24, 0.08)
    box((0.06, 0.06, 0.12), (-0.2, 0.5, hz1 + 0.09), m["galv"])
    cylinder(0.008, 0.16, (-0.45, 0.55, hz1 + 0.08), m["steel"], verts=6)
    # Spouts from the distributor under the head house to every silo.
    smb = MeshBuilder("spouts")
    src = Vector((-0.08, 0.36, 1.56))
    for x, y in silos:
        smb.tube([src + Vector((0, (y - 0.36) * 0.15, 0)), Vector((x - 0.02, y, sh + 0.06))], 0.016, m["galv"], sides=8)
    smb.box(tuple(src), (0.06, 0.12, 0.08), m["galv"])
    smb.finish()
    # Receiving pit before the tower, a truck tipping grain into it.
    box((0.34, 0.22, 0.012), (-0.36, -0.06, 0.006), m["girder"], bevel=False)
    gmb = MeshBuilder("grate")
    for k in range(11):
        gmb.box((-0.52 + k * 0.032, -0.06, 0.014), (0.006, 0.2, 0.006), m["galv"])
    gmb.finish()
    heap(m, -0.36, 0.04, 0.08, m["grain"], seed=2, squash=0.4)
    grain_truck(m, -0.36, -0.36, rot=-math.pi / 2)
    # The scale house at the front, a weighbridge before it.
    sx, sy = 0.56, -0.56
    box((0.32, 0.26, 0.26), (sx, sy, 0.13), m["render"])
    sf, sl = Wall("-y", sy - 0.13), Wall("-x", sx - 0.16)
    modern.ribbon_windows(m, sf, sx - 0.12, sx + 0.12, 0.17, h=0.08, panes=3, lit=(1,))
    modern.ribbon_windows(m, sl, sy - 0.08, sy + 0.08, 0.17, h=0.08, panes=2)
    modern.flat_roof(m, sx - 0.16, sx + 0.16, sy - 0.13, sy + 0.13, 0.26, parapet=0.04, seed=5, units=0)
    sf.box(sx - 0.09, 0.08, 0.06, 0.16, 0.012, m["team"], out=0.0)
    box((0.48, 0.2, 0.014), (0.12, -0.62, 0.007), m["steel"], bevel=False)
    box((0.5, 0.22, 0.008), (0.12, -0.62, 0.003), m["dark_concrete"], bevel=False)
    modern.street_light(m, 0.92, -0.1, h=0.78, turn=math.radians(200))
    for x in (0.3, 0.86):
        modern.bollard(m, x, -0.88)
    drum(m, -0.84, 0.0, mat=m["clad"])


def cyclone(m, x, y, z0=0.38, r=0.1):
    """A sawdust cyclone on a steel stand: a cone over a drum, its outlet
    pipe on top and a chute down into a bin."""
    mb = MeshBuilder("cyclone_stand")
    for sx in (-1, 1):
        for sy in (-1, 1):
            beam(mb, (x + sx * 0.09, y + sy * 0.09, 0.0), (x + sx * 0.08, y + sy * 0.08, z0 + 0.22), 0.018, m["girder"])
        beam(mb, (x + sx * 0.09, y - 0.09, 0.05), (x + sx * 0.09, y + 0.09, z0 - 0.02), 0.008, m["girder"])
    mb.box((x, y, z0 + 0.14), (0.2, 0.2, 0.015), m["girder"])
    mb.finish()
    cylinder(0.025, 0.22, (x, y, z0 + 0.11), m["galv"], verts=16, radius_top=r)
    cylinder(r, 0.22, (x, y, z0 + 0.33), m["galv"], verts=24)
    cylinder(r + 0.008, 0.02, (x, y, z0 + 0.44), m["galv"], verts=24)
    cylinder(0.035, 0.1, (x, y, z0 + 0.49), m["galv"], verts=14)
    cylinder(0.045, 0.02, (x, y, z0 + 0.55), m["galv"], verts=14, radius_top=0.012)
    cylinder(0.02, z0 - 0.1, (x, y, (z0 + 0.1) / 2), m["galv"], verts=10)


def lumber_mill():
    """An industrial sawmill: a processing hall of ribbed sheeting with a
    team roller door and an outfeed conveyor carrying boards out, a
    dust cyclone on its stand, an open-fronted lumber shed of packaged
    timber, and a team forklift carrying a package across the yard."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=54, mat=m["asphalt"])
    # The hall: walls of light sheeting, a low gable along Y so its end
    # wall faces the yard, skylight panels in the roof.
    x0, x1, y0, y1, z1 = -0.28, 0.95, 0.05, 0.95, 0.5
    front, left, mb = clad_shed(m, x0, x1, y0, y1, z1, m["clad_light"], holes_front=((0.05, 0.37, 0.0, 0.34), (0.55, 0.85, 0.3, 0.4)), holes_left=((0.25, 0.75, 0.32, 0.42),))
    rise = 0.16
    gable_core(mb, x0 + 0.01, x1 - 0.01, y0 + 0.01, y1 - 0.01, z1, rise, tint(m["clad_light"], 0.75), along="y")
    clad_gable(mb, front, x0, x1, z1, rise, m["clad_light"])
    ribbed_gable(mb, x0, x1, y0, y1, z1, rise, m["galv"], along="y", cap=m["galv"])
    for k in range(3):
        yy = y0 + 0.2 + k * 0.26
        mb.box((x0 + 0.33, yy, z1 + rise * 0.5 + 0.024), (0.3, 0.12, 0.008), m["curtain"], rot=(0, -math.atan2(rise, (x1 - x0) / 2), 0))
    _recess(mb, front, 0.21, 0.32, 0.34, m, inner=tint(m["window"], 1.0))
    window(mb, front, 0.7, 0.35, 0.3, 0.1, m, lit=True)
    window(mb, left, 0.5, 0.37, 0.5, 0.1, m)
    mb.box(((x0 + x1) / 2, y0 - 0.02, z1 - 0.02), (x1 - x0 + 0.04, 0.02, 0.03), m["team"])
    mb.box((x0 - 0.02, (y0 + y1) / 2, z1 - 0.02), (0.02, y1 - y0 + 0.04, 0.03), m["team"])
    mb.finish()
    rmb = MeshBuilder("roller_door")
    roller_door(rmb, front, 0.21, 0.32, 0.34, m["team"], m["girder"], out=0.022, open_h=0.26)
    rmb.finish()
    plate_sign(m, front, 0.7, 0.2, 0.26, 0.08)
    # The outfeed conveyor: boards riding out of the hall on a roller deck.
    conveyor(m, (0.21, 0.18, 0.2), (0.21, -0.48, 0.2), width=0.16, legs=(0.25, 0.75))
    rng = random.Random(8)
    for k in range(6):
        box((0.36 + rng.uniform(-0.02, 0.02), 0.06, 0.014), (0.21 + rng.uniform(-0.01, 0.01), 0.1 - k * 0.09, 0.236), rng.choice(variants(m["sawn"], 0.08)), rot=(0, 0, rng.uniform(-0.04, 0.04)))
    # The dust cyclone and its duct off the hall roof.
    cyclone(m, 0.72, -0.4)
    dmb = MeshBuilder("duct")
    duct(dmb, [(0.72, 0.22, z1 + 0.1), (0.72, -0.12, z1 + 0.1), (0.72, -0.29, 0.8)], 0.03, m["galv"], flanges=m["galv"])
    dmb.finish()
    bin_ = MeshBuilder("sawdust_bin")
    for s in (-1, 1):
        bin_.box((0.72, -0.4 + s * 0.075, 0.06), (0.22, 0.012, 0.12), m["clad_dark"])
        bin_.box((0.72 + s * 0.105, -0.4, 0.06), (0.012, 0.16, 0.12), m["clad_dark"])
    bin_.finish()
    sphere(0.09, (0.72, -0.4, 0.1), m["sawdust"], scale=(1.15, 0.85, 0.45), subdiv=2)
    # The lumber shed: an open front of steel columns under a mono-pitch
    # roof, packaged timber on two levels of racking.
    sx0, sx1, sy0, sy1 = -0.95, -0.36, -0.28, 0.92
    smb = MeshBuilder("lumber_shed")
    for yy in (sy0, (sy0 + sy1) / 2, sy1):
        beam(smb, (sx0, yy, 0.0), (sx0, yy, 0.6), 0.03, m["girder"])
        beam(smb, (sx1, yy, 0.0), (sx1, yy, 0.5), 0.03, m["girder"])
        beam(smb, (sx0 - 0.05, yy, 0.61), (sx1 + 0.04, yy, 0.51), 0.025, m["girder"], h=0.04)
    sheet(smb, (sx0 - 0.08, sy0 - 0.05, 0.645), (0, sy1 - sy0 + 0.1, 0), (sx1 - sx0 + 0.12, 0, -0.1), m["galv"], pitch=0.05)
    clad(smb, Wall("+x", sx1), sy0, sy1, 0.0, 0.5, m["clad_light"])
    smb.finish()
    for k, yy in enumerate((-0.12, 0.17, 0.46, 0.75)):
        lumber_pack(m, -0.66, yy, rot=0.0, length=0.5, width=0.24, layers=4, seed=10 + k)
        if k != 2:
            lumber_pack(m, -0.66, yy, z=0.152, rot=0.0, length=0.48, width=0.24, layers=3, wrap=m["team"] if k % 2 else None, seed=20 + k)
    # Packages waiting at the front, a forklift bringing another.
    lumber_pack(m, 0.55, -0.78, rot=0.0, length=0.48, width=0.22, layers=4, seed=30)
    forklift(m, -0.18, -0.55, rot=math.pi * 0.85, seed=31)
    modern.bollard(m, -0.3, -0.9)
    modern.bollard(m, 0.0, -0.9)


def ladle_car(m, x, y, rot=0.0):
    """A transfer car on rails carrying a ladle of molten steel."""
    glow, hot = mdl._glow()
    root = mdl._root(x, y, 0.0, rot)
    box((0.26, 0.2, 0.05), (0, 0, 0.055), m["girder"], parent=root)
    for dx in (-0.09, 0.09):
        for s in (-1, 1):
            cylinder(0.03, 0.02, (dx, s * 0.075, 0.035), m["steel"], verts=12, rot=(math.radians(90), 0, 0), parent=root)
    for s in (-1, 1):
        box((0.04, 0.02, 0.12), (0, s * 0.1, 0.14), m["girder"], parent=root)
    cylinder(0.085, 0.2, (0, 0, 0.18), m["girder"], verts=20, radius_top=0.1, parent=root)
    ring(0.093, 0.01, (0, 0, 0.18), m["team"], parent=root, segments=20)
    ring(0.1, 0.012, (0, 0, 0.28), m["steel"], parent=root, segments=20)
    for s in (-1, 1):
        cylinder(0.022, 0.03, (0, s * 0.1, 0.24), m["steel"], verts=10, rot=(math.radians(90), 0, 0), parent=root)
    cylinder(0.088, 0.01, (0, 0, 0.278), hot, verts=20, parent=root)
    cylinder(0.05, 0.012, (0.02, 0.01, 0.279), glow, verts=12, parent=root)
    box((0.04, 0.03, 0.025), (0.1, 0, 0.27), m["girder"], rot=(0, -0.3, 0), parent=root)
    return root


def smelter():
    """A compact steelworks: an electric arc furnace hall of dark sheeting
    under a louvred monitor roof, its open door glowing, a ladle of molten
    steel on a transfer car, a fume duct to the baghouse, two stacks with
    team bands, a scrap pile and a slag heap."""
    m = mats()
    glow, hot = mdl._glow()
    mdl.dirt_patch(1.0, 1.0, seed=57, mat=m["dark_concrete"])
    # The stacks behind, banded in the team's colour.
    for sx, sy, r, h in ((-0.12, 0.86, 0.075, 2.05), (0.26, 0.88, 0.06, 1.8)):
        cylinder(r + 0.03, 0.06, (sx, sy, 0.03), m["concrete"], verts=20)
        cylinder(r, h, (sx, sy, h / 2), m["steel"], verts=20, radius_top=r * 0.9)
        for zz in (h - 0.18, h - 0.06):
            cylinder(r * 0.93, 0.07, (sx, sy, zz), m["team"], verts=20)
        cylinder(r * 0.92, 0.025, (sx, sy, h + 0.01), m["girder"], verts=20)
        cylinder(r * 0.7, 0.01, (sx, sy, h + 0.022), m["coal"], verts=16)
        for zz in (0.5, 1.0, 1.5):
            if zz < h - 0.25:
                ring(r * (1 - 0.1 * zz / h) + 0.004, 0.005, (sx, sy, zz), m["girder"], segments=20)
    # The melt shop: dark sheeting, a monitor along the ridge.
    x0, x1, y0, y1, z1 = -0.2, 0.95, -0.08, 0.74, 0.68
    door = (0.08, 0.4, 0.0, 0.46)
    core = tint(m["clad_dark"], 0.75)
    box((x1 - x0 - 0.02, y1 - y0 - 0.21, z1), ((x0 + x1) / 2, (y0 + 0.2 + y1 - 0.01) / 2, z1 / 2), core, bevel=False)
    for a, b in ((x0 + 0.01, door[0]), (door[1], x1 - 0.01)):
        box((b - a, 0.19, z1), ((a + b) / 2, y0 + 0.105, z1 / 2), core, bevel=False)
    box((door[1] - door[0], 0.19, z1 - door[3]), ((door[0] + door[1]) / 2, y0 + 0.105, (z1 + door[3]) / 2), core, bevel=False)
    front, left = Wall("-y", y0), Wall("-x", x0)
    mb = MeshBuilder("melt_shop")
    clad(mb, front, x0, x1, 0.0, z1, m["clad_dark"], holes=(door, (0.6, 0.86, 0.5, 0.6)))
    clad(mb, left, y0, y1, 0.0, z1, m["clad_dark"], holes=((0.15, 0.55, 0.5, 0.6),))
    for (xx, yy) in ((x0, y0), (x1, y0), (x0, y1)):
        mb.box((xx, yy, z1 / 2), (0.04, 0.04, z1), m["girder"])
    rise = 0.12
    gable_core(mb, x0 + 0.01, x1 - 0.01, y0 + 0.01, y1 - 0.01, z1, rise, tint(m["clad_dark"], 0.75))
    clad_gable(mb, left, y0, y1, z1, rise, m["clad_dark"])
    ribbed_gable(mb, x0, x1, y0, y1, z1, rise, m["galv"])
    yc = (y0 + y1) / 2
    mz = z1 + rise
    mb.box(((x0 + x1) / 2, yc, mz + 0.05), (x1 - x0 - 0.1, 0.22, 0.1), tint(m["clad_dark"], 0.7))
    for s in (-1, 1):
        for k in range(14):
            mb.box((x0 + 0.1 + k * (x1 - x0 - 0.2) / 13, yc + s * 0.112, mz + 0.05), (0.06, 0.012, 0.012), m["galv"], rot=(s * 0.6, 0, 0))
            mb.box((x0 + 0.1 + k * (x1 - x0 - 0.2) / 13, yc + s * 0.112, mz + 0.075), (0.06, 0.012, 0.012), m["galv"], rot=(s * 0.6, 0, 0))
    sheet(mb, (x0 - 0.0, yc - 0.15, mz + 0.1), (x1 - x0 - 0.0, 0, 0), (0, 0.15, 0.04), m["galv"], pitch=0.05)
    sheet(mb, (x0 - 0.0, yc + 0.15, mz + 0.1), (x1 - x0 - 0.0, 0, 0), (0, -0.15, 0.04), m["galv"], pitch=0.05)
    # The door: steel reveals, the inside dark and the furnace glowing deep in it.
    u0, u1, _, dz = door
    for u in (u0, u1):
        mb.box((u, y0 + 0.08, dz / 2), (0.02, 0.18, dz), m["girder"])
    mb.box(((u0 + u1) / 2, y0 + 0.08, dz + 0.01), (u1 - u0 + 0.02, 0.18, 0.02), m["girder"])
    mb.box(((u0 + u1) / 2, y0 - 0.02, dz + 0.04), (u1 - u0 + 0.06, 0.04, 0.05), m["hazard"])
    mb.box(((u0 + u1) / 2, y0 + 0.19, dz / 2), (u1 - u0, 0.01, dz), m["window"])
    window(mb, front, 0.73, 0.55, 0.26, 0.1, m, lit=True)
    window(mb, left, 0.35, 0.55, 0.4, 0.1, m, lit=True)
    mb.finish()
    box((0.18, 0.012, 0.16), ((u0 + u1) / 2 + 0.02, y0 + 0.185, 0.12), glow, bevel=False)
    box((0.09, 0.012, 0.07), ((u0 + u1) / 2 + 0.02, y0 + 0.18, 0.09), hot, bevel=False)
    box((u1 - u0 - 0.04, 0.16, 0.006), ((u0 + u1) / 2, y0 + 0.1, 0.004), tint(m["dark_concrete"], 0.7), bevel=False)
    plate_sign(m, front, 0.73, 0.38, 0.3, 0.08)
    # Fume duct from the furnace roof over to the baghouse, and on to the stack.
    bx0, bx1, by0, by1 = -0.95, -0.52, 0.22, 0.88
    bz0, bz1 = 0.36, 0.9
    dmb = MeshBuilder("ducts")
    duct(dmb, [(0.25, 0.3, mz + 0.1), (0.25, 0.3, 1.18), (-0.73, 0.3, 1.18), (-0.73, 0.4, bz1 + 0.02)], 0.055, m["galv"], flanges=m["steel"])
    duct(dmb, [(-0.6, 0.82, bz0 + 0.1), (-0.3, 0.86, 0.3), (-0.12 - 0.07, 0.86, 0.3)], 0.045, m["galv"], flanges=m["steel"])
    for sy in (-1, 1):
        beam(dmb, (-0.36, 0.3 + sy * 0.06, 0.0), (-0.36, 0.3 + sy * 0.03, 1.12), 0.022, m["girder"])
    for zz in (0.3, 0.6, 0.9):
        beam(dmb, (-0.36, 0.25, zz), (-0.36, 0.35, zz), 0.012, m["girder"])
    beam(dmb, (-0.4, 0.3, 1.12), (-0.32, 0.3, 1.12), 0.02, m["girder"])
    dmb.finish()
    # The baghouse on its legs, hoppers beneath.
    bmb = MeshBuilder("baghouse")
    for xx in (bx0 + 0.04, bx1 - 0.04):
        for yy in (by0 + 0.04, (by0 + by1) / 2, by1 - 0.04):
            beam(bmb, (xx, yy, 0.0), (xx, yy, bz0 + 0.1), 0.026, m["girder"])
    bmb.box(((bx0 + bx1) / 2, (by0 + by1) / 2, (bz0 + bz1) / 2 + 0.05), (bx1 - bx0, by1 - by0, bz1 - bz0 - 0.1), tint(m["clad"], 0.8))
    clad(bmb, Wall("-x", bx0), by0, by1, bz0 + 0.1, bz1, m["clad"], pitch=0.05)
    clad(bmb, Wall("-y", by0), bx0, bx1, bz0 + 0.1, bz1, m["clad"], pitch=0.05)
    bmb.box(((bx0 + bx1) / 2, (by0 + by1) / 2, bz1 + 0.01), (bx1 - bx0 + 0.03, by1 - by0 + 0.03, 0.02), m["galv"])
    for k in range(int((by1 - by0) / 0.06)):
        yy = by0 + 0.04 + k * 0.06
        beam(bmb, ((bx0 + bx1) / 2 - 0.15, yy, bz1 + 0.02), ((bx0 + bx1) / 2 - 0.15, yy, bz1 + 0.06), 0.012, m["galv"])
    bmb.box(((bx0 + bx1) / 2 - 0.15, (by0 + by1) / 2, bz1 + 0.07), (0.03, by1 - by0 - 0.04, 0.01), m["galv"])
    for zz in (bz1 + 0.05, bz1 + 0.09):
        beam(bmb, (bx0 + 0.01, by0 + 0.01, zz), (bx1 - 0.01, by0 + 0.01, zz), 0.006, m["hazard"])
        beam(bmb, (bx0 + 0.01, by0 + 0.01, zz), (bx0 + 0.01, by1 - 0.01, zz), 0.006, m["hazard"])
    for k in range(4):
        beam(bmb, (bx0 + 0.01 + k * (bx1 - bx0 - 0.02) / 3, by0 + 0.01, bz1), (bx0 + 0.01 + k * (bx1 - bx0 - 0.02) / 3, by0 + 0.01, bz1 + 0.09), 0.006, m["hazard"])
        beam(bmb, (bx0 + 0.01, by0 + 0.01 + k * (by1 - by0 - 0.02) / 3, bz1), (bx0 + 0.01, by0 + 0.01 + k * (by1 - by0 - 0.02) / 3, bz1 + 0.09), 0.006, m["hazard"])
    bmb.finish()
    for yy in (by0 + 0.17, by1 - 0.17):
        cylinder(0.03, 0.18, ((bx0 + bx1) / 2, yy, bz0 + 0.0), tint(m["clad"], 0.8), verts=4, radius_top=0.2, rot=(0, 0, math.pi / 4))
        cylinder(0.02, 0.06, ((bx0 + bx1) / 2, yy, bz0 - 0.12), m["steel"], verts=8)
    # Rails out of the door, the ladle car on them.
    for dx in (-0.075, 0.075):
        box((0.02, 0.9, 0.015), ((u0 + u1) / 2 + dx, y0 - 0.38, 0.008), m["steel"], bevel=False)
    for k in range(8):
        box((0.22, 0.03, 0.01), ((u0 + u1) / 2, y0 + 0.02 - k * 0.11, 0.005), m["girder"], bevel=False)
    ladle_car(m, (u0 + u1) / 2, -0.38, rot=math.pi / 2)
    # Scrap waiting for the furnace, and the slag tipped beside it.
    scrap_heap(m, -0.6, -0.1, 0.24, seed=57)
    heap(m, -0.62, -0.62, 0.22, m["slag"], seed=59, squash=0.55, chunks=(m["slag"],))
    for k, (dx, dy) in enumerate(((-0.04, -0.12), (0.1, -0.05), (-0.12, 0.02))):
        sphere(0.025, (-0.62 + dx, -0.62 + dy, 0.09 - 0.02 * k), glow, subdiv=1)
    # A charging bucket of scrap and steel billets cooling on a rack.
    cylinder(0.08, 0.14, (-0.28, -0.58, 0.07), m["girder"], verts=16, radius_top=0.095)
    for k in range(4):
        box((0.08, 0.03, 0.02), (-0.28 + 0.02 * k - 0.03, -0.58, 0.15), m["rust"], rot=(0, 0.3, k))
    for s in (-1, 1):
        box((0.04, 0.3, 0.05), (0.62 + s * 0.14, -0.62, 0.025), m["girder"])
    for level in range(2):
        for k in range(5 - level):
            mat = glow if (level == 1 and k == 1) else m["steel"]
            box((0.36, 0.045, 0.045), (0.62, -0.72 + k * 0.05 + level * 0.025, 0.074 + level * 0.046), mat)
    modern.street_light(m, 0.92, -0.25, h=0.78, turn=math.radians(200))
