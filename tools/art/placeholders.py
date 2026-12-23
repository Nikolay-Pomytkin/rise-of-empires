"""Stand-in pictures for things whose art isn't made yet.

    python3 tools/art/placeholders.py

Each is flat, edged in magenta and black, and says TEMP across it, so nobody
takes it for finished work. It writes the PNGs under client/assets/sprites and
puts their lines in client/assets/data/art.roe, in place of any already there,
so it can be run again. A full bake (post.py) drops these lines. Once a thing
has real art under the same names, take it off the lists below; when they are
empty, delete this script.

Needs Pillow 10.1 or newer (its built-in font at any size).
"""

from pathlib import Path
import re

from PIL import Image, ImageChops, ImageDraw, ImageFont

ASSETS = Path(__file__).resolve().parents[2] / "client/assets"
SPRITES = ASSETS / "sprites"
MANIFEST = ASSETS / "data/art.roe"

# Texture pixels to a tile's width, as every building sprite has them
# (`density` 3.0 in art.roe, 64 world pixels to a tile).
TILE = 192
# The ring a building's selection is drawn at, in texture pixels a tile.
FOOTPRINT = 169.7
CULTURES = ("", "_mediterranean", "_asian")
# Drawn this much larger and scaled down, for smooth edges.
FINE = 2

MAGENTA = (255, 0, 200, 255)
BLACK = (18, 14, 22, 255)
PALE = (255, 214, 246, 255)
GREY = (92, 88, 100, 255)
CLEAR = (0, 0, 0, 0)

# Buildings: name, side in tiles, and what is written on it.
BUILDINGS = {
    "airfield": (5, "AIRFIELD"),
    "anti_air_gun": (2, "AA GUN"),
}
UNITS = {"squadron": "PLANES"}
# Planes from above, nose to the right. The client turns them on the ground's
# plane and flies them three to a squadron (client/src/aircraft.rs), so they
# are no sheets of a unit's and have no line in art.roe.
FLIGHTS = ("squadron_industrial", "squadron_modern")


def font(size):
    return ImageFont.load_default(size=size)


def write(draw, at, text, size, fill=PALE, edge=BLACK):
    draw.multiline_text(at, text, font=font(size), fill=fill, anchor="mm",
                        align="center", stroke_width=max(1, size // 9),
                        stroke_fill=edge)


def hazard(size, stripe):
    """Magenta and black stripes, on the slant."""
    image = Image.new("RGBA", size, MAGENTA)
    draw = ImageDraw.Draw(image)
    w, h = size
    for x in range(-h, w + h, stripe * 2):
        draw.polygon([(x, h), (x + stripe, h), (x + stripe + h, 0), (x + h, 0)], fill=BLACK)
    return image


def plane(draw, centre, r, fill, edge=BLACK):
    """A plane from above, its nose up."""
    x, y = centre
    shape = [(0, -1), (.13, -.72), (.16, -.3), (1, -.08), (1, .16), (.16, .14),
             (.12, .62), (.42, .78), (.42, .95), (0, .86)]
    shape += [(-a, b) for a, b in reversed(shape)]
    draw.polygon([(x + a * r, y + b * r) for a, b in shape], fill=fill, outline=edge,
                 width=max(1, int(r / 14)))


def gun(draw, centre, r, fill, edge=BLACK):
    """Two barrels raised from a round mount."""
    x, y = centre
    for side in (-.16, .16):
        draw.line([(x + side * r, y), (x + (side + .62) * r, y - 1.05 * r)],
                  fill=edge, width=max(3, int(r * .2)))
        draw.line([(x + side * r, y), (x + (side + .6) * r, y - 1.0 * r)],
                  fill=PALE, width=max(1, int(r * .09)))
    draw.ellipse([x - .62 * r, y - .3 * r, x + .62 * r, y + .42 * r], fill=fill, outline=edge,
                 width=max(1, int(r / 14)))


def building(name, tiles, label):
    """The building's base and team layers, and its anchor and pick box."""
    w, tall = TILE * tiles, TILE * tiles // 2
    up = TILE // 2 + 24 * tiles
    size = (w * FINE, (tall + up) * FINE)
    middle = (size[0] / 2, (up + tall / 2) * FINE)

    def diamond(inset):
        rx, ry = (w / 2 - inset * 2) * FINE, (tall / 2 - inset) * FINE
        x, y = middle
        return [(x, y - ry), (x + rx, y), (x, y + ry), (x - rx, y)]

    base = Image.new("RGBA", size, CLEAR)
    edge = Image.new("L", size, 0)
    ImageDraw.Draw(edge).polygon(diamond(3), fill=255)
    base.paste(hazard(size, 22 * FINE), (0, 0), edge)
    draw = ImageDraw.Draw(base)
    draw.polygon(diamond(22), fill=GREY)
    team = Image.new("RGBA", size, CLEAR)
    over = ImageDraw.Draw(team)
    x, y = middle
    if name == "airfield":
        # A strip along the grid's x, and a hangar behind it.
        def at(gx, gz, height=0):
            return (x + (gx - gz) * TILE / 2 * FINE,
                    y - (gx + gz) * TILE / 4 * FINE - height * FINE)

        draw.polygon([at(-2.1, -1.5), at(2.1, -1.5), at(2.1, -.4), at(-2.1, -.4)], fill=BLACK)
        for step in range(-4, 5):
            draw.line([at(step * .45 - .14, -.95), at(step * .45 + .14, -.95)],
                      fill=PALE, width=6 * FINE)
        low, high = (-.4, .5), (1.9, 1.9)
        roof = [at(low[0], low[1], 70), at(high[0], low[1], 70), at(high[0], high[1], 70),
                at(low[0], high[1], 70)]
        draw.polygon([at(low[0], low[1]), at(high[0], low[1]), roof[1], roof[0]], fill=(176, 0, 138, 255))
        draw.polygon([at(low[0], low[1]), at(low[0], high[1]), roof[3], roof[0]], fill=(120, 0, 94, 255))
        draw.polygon(roof, fill=PALE, outline=BLACK)
        over.polygon(roof, fill=(235, 235, 235, 255))
    else:
        gun(draw, (x, y - 26 * FINE), 74 * FINE, PALE)
        over.ellipse([x - 40 * FINE, y - 44 * FINE, x + 40 * FINE, y - 2 * FINE],
                     fill=(235, 235, 235, 255))
    text = 30 * FINE if tiles > 3 else 22 * FINE
    write(draw, (x, y + tall * .27 * FINE), label + "\nTEMP", text)
    # What is written stays legible over the team's colour.
    mask = Image.new("L", size, 255)
    ImageDraw.Draw(mask).multiline_text((x, y + tall * .27 * FINE), label + "\nTEMP",
                                        font=font(text), fill=0, anchor="mm", align="center",
                                        stroke_width=text // 9, stroke_fill=0)
    team.putalpha(ImageChops.multiply(team.getchannel("A"), mask))

    layers = {layer: image.resize((w, tall + up), Image.LANCZOS)
              for layer, image in (("base", base), ("team", team))}
    left, top, right, bottom = layers["base"].getchannel("A").getbbox()
    # Nothing empty above it: the health bar goes over the picture's top.
    layers = {layer: image.crop((0, top, w, tall + up)) for layer, image in layers.items()}
    height = tall + up - top
    line = (f'(path: "sprites/buildings/{name}_{{layer}}.png", size: ({w}, {height}), '
            f"anchor: ({w / 2:.2f}, {tall / 2:.2f}), footprint: {FOOTPRINT * tiles:.1f}, "
            f"pick: Some(({left}, 0, {right}, {bottom - top})))")
    return layers, line


def flight(name):
    """A plane's base and team layers, 160 pixels a side."""
    side, fine = 160, 4
    s = side * fine

    def at(points):
        return [(s / 2 * (1 + x), s / 2 * (1 + y)) for x, y in points]

    def both(points):
        return [points, [(x, -y) for x, y in points]]

    if name == "squadron_industrial":
        wings = [[(-.08, -.78), (.16, -.78), (.16, .78), (-.08, .78)],
                 [(.2, -.95), (.46, -.95), (.46, .95), (.2, .95)]]
        body = [(.82, -.07), (.5, -.13), (-.3, -.1), (-.9, -.04), (-.9, .04), (-.3, .1),
                (.5, .13), (.82, .07)]
        tail = [[(-.92, -.36), (-.68, -.36), (-.68, .36), (-.92, .36)]]
        tips = both([(.2, .72), (.46, .72), (.46, .95), (.2, .95)])
        bands = both([(.2, .24), (.46, .24), (.46, .56), (.2, .56)])
    else:
        wings = both([(.42, .05), (-.3, .95), (-.55, .95), (-.32, .05)])
        body = [(.95, 0), (.62, -.1), (-.7, -.11), (-.86, -.05), (-.86, .05), (-.7, .11), (.62, .1)]
        tail = both([(-.52, .04), (-.8, .42), (-.94, .42), (-.84, .04)])
        tips = both([(-.12, .725), (-.3, .95), (-.55, .95), (-.483, .725)])
        bands = both([(.26, .25), (.02, .55), (-.432, .55), (-.366, .25)])

    base = Image.new("RGBA", (s, s), CLEAR)
    draw = ImageDraw.Draw(base)
    pen = 5 * fine
    for part in (*wings, *tail, body):
        draw.line(at(part) + at(part[:2]), fill=BLACK, width=pen, joint="curve")
    for part in (*wings, *tail, body):
        draw.polygon(at(part), fill=(196, 198, 204, 255))
    draw.polygon(at(body), fill=(168, 171, 180, 255), outline=BLACK, width=fine)
    draw.ellipse([*at([(.02, -.07)])[0], *at([(.24, .07)])[0]], fill=BLACK)
    if name == "squadron_industrial":
        draw.line(at([(.86, -.3), (.86, .3)]), fill=(40, 34, 48, 190), width=2 * fine)
    # The ends of the wings striped as every stand-in's edge is.
    stripes = hazard((s, s), 9 * fine)
    ends = Image.new("L", (s, s), 0)
    for tip in tips:
        ImageDraw.Draw(ends).polygon(at(tip), fill=255)
    base.paste(stripes, (0, 0), ends)
    # Bands in the owner's colour, inside the tips.
    team = Image.new("RGBA", (s, s), CLEAR)
    for band in bands:
        ImageDraw.Draw(team).polygon(at(band), fill=(225, 225, 225, 255))
    spine = [(-.35, -.06), (.0, -.06), (.0, .06), (-.35, .06)]
    ImageDraw.Draw(team).polygon(at(spine), fill=(200, 200, 200, 255))
    return {layer: image.resize((side, side), Image.LANCZOS)
            for layer, image in (("base", base), ("team", team))}


def card(side, label, picture):
    """A square picture: striped edge, dark middle, something drawn and TEMP."""
    s = side * FINE
    image = hazard((s, s), 14 * FINE)
    draw = ImageDraw.Draw(image)
    rim = 13 * FINE
    draw.rectangle([rim, rim, s - rim, s - rim], fill=(46, 38, 56, 255), outline=PALE, width=FINE)
    picture(draw, s)
    write(draw, (s / 2, s * .73), label, 21 * FINE)
    write(draw, (s / 2, s * .85), "TEMP", 15 * FINE, fill=MAGENTA)
    return image.resize((side, side), Image.LANCZOS)


def planes(draw, s):
    for dx, dy in ((0, -.05), (-.21, .1), (.21, .1)):
        plane(draw, (s * (.5 + dx), s * (.33 + dy)), s * .13, PALE)


def picture_of(name):
    if name == "anti_air_gun":
        return lambda draw, s: gun(draw, (s * .46, s * .5), s * .24, PALE)
    if name == "airfield":
        def strip(draw, s):
            draw.polygon([(s * .3, s * .56), (s * .42, s * .16), (s * .58, s * .16), (s * .7, s * .56)],
                         fill=BLACK, outline=PALE)
            for k in range(4):
                draw.line([(s * .5, s * (.2 + k * .1)), (s * .5, s * (.25 + k * .1))],
                          fill=PALE, width=3 * FINE)
            plane(draw, (s * .5, s * .36), s * .1, MAGENTA)
        return strip
    return planes


def put(manifest, section, name, value):
    """Set `name` in `section` of the manifest, on a line of its own."""
    line = f'        "{name}": {value},\n'
    old = re.compile(rf'^        "{re.escape(name)}": .*\n', re.M)
    start = manifest.index(f"\n    {section}: {{\n") + len(f"\n    {section}: {{\n")
    end = manifest.index("\n    },\n", start) + 1
    body = manifest[start:end]
    body = old.sub(lambda _: line, body) if old.search(body) else body + line
    return manifest[:start] + body + manifest[end:]


def main():
    manifest = MANIFEST.read_text()
    for name, (tiles, label) in BUILDINGS.items():
        layers, line = building(name, tiles, label)
        for layer, image in layers.items():
            image.save(SPRITES / f"buildings/{name}_{layer}.png", optimize=True)
        for culture in CULTURES:
            # One picture does for every culture.
            manifest = put(manifest, "sprites", name + culture, line)
    (SPRITES / "aircraft").mkdir(exist_ok=True)
    for name in FLIGHTS:
        for layer, image in flight(name).items():
            image.save(SPRITES / f"aircraft/{name}_{layer}.png", optimize=True)
    for name, label in {**{b: text for b, (_, text) in BUILDINGS.items()}, **UNITS}.items():
        looks = CULTURES if name in BUILDINGS else ("",)
        base = card(192, label, picture_of(name))
        for culture in looks:
            path = f"sprites/portraits/{name}{culture}_{{layer}}.png"
            base.save(ASSETS / path.format(layer="base"), optimize=True)
            # A bar of the owner's colour along the top.
            team = Image.new("RGBA", (192, 192), CLEAR)
            ImageDraw.Draw(team).rectangle([15, 15, 176, 24], fill=(235, 235, 235, 255))
            team.save(ASSETS / path.format(layer="team"), optimize=True)
            manifest = put(manifest, "portraits", name + culture, f'"{path}"')
    MANIFEST.write_text(manifest)


if __name__ == "__main__":
    main()
