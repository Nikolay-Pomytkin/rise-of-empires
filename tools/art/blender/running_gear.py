"""Road dust picked up on moving rims, visible even when the nuts blur."""

import math

from kit import MeshBuilder, paint


def scuff(hub, face, radius, repeats=1, offset=0.0, spoked=False):
    """A broad, broken arc on the outer cheek of the tyre. Its repetition
    must divide the turn baked into a loop. Parent it to the spinning hub.
    """
    dust = paint("tyre_dust", (.78, .64, .43), (.49, .36, .22), scale=22)
    mb = MeshBuilder("tyre_dust")
    outer = .96 if spoked else .86
    for i in range(repeats):
        start = offset + math.tau * i / repeats
        for lo, hi, inner in ((-.42, .39, .54), (.47, .65, .69)):
            if spoked:
                inner = .81
            rings = []
            for j in range(7):
                a = start + lo + (hi - lo) * j / 6
                rings.append([(r * radius * math.sin(a), y, r * radius * math.cos(a))
                              for r, y in ((inner, face * .88), (outer, face * .88),
                                           (outer, face), (inner, face))])
            mb.loft(rings, dust)
    mark = mb.finish(parent=hub)
    mark.hide_render = True
    return mark
