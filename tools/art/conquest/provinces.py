"""Build the Conquest coastline and province mesh. See docs/conquest.md."""

import itertools
import json
import math
from collections import defaultdict
from pathlib import Path

import numpy as np
import shapely as geo

# Natural Earth Admin 0 countries v5.1.2, grouped by the campaign's provinces.
# These groups describe the artwork only. The playable routes live in conquest.roe.
GROUPS = {
    "britain": "FRO GBR IMN IRL",
    "gaul": "AND FRA MCO",
    "iberia": "ESP PRT",
    "italy": "ITA MLT SMR VAT",
    "balkans": "ALB BGR BIH GRC KOS MKD MNE SRB",
    "rhine": "AUT BEL CHE CZE DEU LIE LUX NLD",
    "danube": "BLR EST HRV HUN LTU LVA MDA POL ROU SVK SVN UKR",
    "north": "ALD DNK FIN ISL NOR SWE",
    "steppe": "KAZ KGZ TJK TKM UZB",
    "anatolia": "ARM AZE CYN CYP GEO TUR",
    "persia": "AFG IRN IRQ",
    "arabia": "ARE BHR ISR JOR KWT LBN OMN PSX QAT SAU SYR YEM",
    "india": "BGD BTN IND KAS LKA NPL PAK",
    "china": "CHN HKG MAC TWN",
    "mongolia": "MNG",
    "korea": "KOR PRK",
    "japan": "JPN",
    "indochina": "KHM LAO MMR THA VNM",
    "indies": "BRN IDN MYS PHL SGP TLS",
    "australasia": "AUS FJI NCL NZL PNG SLB VUT",
    "maghreb": "DZA LBY MAR SAH TUN",
    "nile": "EGY SDN",
    "sahel": "BEN BFA CIV CPV GHA GIN GMB GNB LBR MLI MRT NER NGA SEN SLE TCD TGO",
    "congo": "AGO CAF CMR COD COG GAB GNQ STP",
    "horn": "BDI DJI ERI ETH KEN RWA SDS SOL SOM TZA UGA",
    "cape": "BWA COM LSO MDG MOZ MUS MWI NAM SWZ ZAF ZMB ZWE",
    "canada": "CAN GRL",
    "mexico": "BLZ CRI GTM HND MEX NIC PAN SLV",
    "caribbean": "BHS CUB DMA DOM HTI JAM LCA PRI TTO",
    "orinoco": "COL GUY SUR VEN",
    "andes": "BOL ECU PER",
    "amazon": "BRA",
    "pampas": "ARG CHL FLK PRY URY",
}


PINS = {
    "britain": [713.3, 112.8],
    "gaul": [727.0, 143.3],
    "iberia": [705.6, 174.6],
    "italy": [762.6, 161.1],
    "balkans": [799.6, 179.1],
    "rhine": [754.0, 125.7],
    "danube": [810.0, 138.9],
    "north": [767.2, 79.4],
    "russia": [848.4, 104.3],
    "siberia": [1009.7, 79.4],
    "pacific": [1170.3, 79.4],
    "steppe": [954.5, 161.1],
    "anatolia": [846.6, 179.1],
    "persia": [928.0, 210.9],
    "arabia": [891.0, 247.3],
    "india": [1021.5, 256.4],
    "china": [1119.9, 206.4],
    "mongolia": [1095.9, 143.3],
    "korea": [1183.3, 183.7],
    "japan": [1229.1, 192.7],
    "indochina": [1113.0, 279.1],
    "indies": [1165.2, 356.0],
    "australasia": [1229.2, 464.7],
    "maghreb": [727.5, 202.0],
    "nile": [838.3, 256.4],
    "sahel": [720.0, 292.7],
    "congo": [805.9, 365.0],
    "horn": [876.0, 328.9],
    "cape": [815.4, 455.6],
    "canada": [386.5, 100.0],
    "west": [314.8, 179.1],
    "east": [418.4, 183.7],
    "mexico": [338.3, 256.4],
    "caribbean": [422.1, 257.8],
    "orinoco": [454.7, 333.4],
    "andes": [441.0, 414.8],
    "amazon": [517.5, 392.2],
    "pampas": [481.1, 514.7],
}


def project(coordinates):
    """Natural Earth I, at the scale of the saved 1440 x 612 camera."""
    lon, lat = np.radians(coordinates.T)
    t = lat**2
    x = (
        0.8707
        - 0.131979 * t
        + t**2 * (-0.013791 + t**2 * (0.003971 * t - 0.001529 * t**2))
    )
    y = 1.007226 + 0.015085 * t - 0.044475 * t**3 + 0.028874 * t**4 - 0.005916 * t**5
    return np.stack([720 + 257 * lon * x, 356 - 257 * lat * y], axis=-1)


def west_of(x, y, slope):
    return geo.Polygon(
        [(0, 0), (x - y * slope, 0), (x + (612 - y) * slope, 612), (0, 612)]
    )


def provinces(features):
    codes = {
        code: province for province, group in GROUPS.items() for code in group.split()
    }
    parts = defaultdict(list)
    for feature in features:
        code = feature["properties"]["ADM0_A3"]
        if code not in codes and code not in ("USA", "RUS"):
            continue
        land = geo.transform(geo.from_geojson(json.dumps(feature["geometry"])), project)
        for piece in geo.get_parts(land):
            x, y = piece.centroid.coords[0]
            # The original campaign groups Alaska with Canada, French Guiana
            # with the Orinoco, and Manchuria with the Eastern Steppe.
            if code == "USA":
                if y < 115:
                    parts["canada"].append(piece)
                else:
                    split = west_of(379.2, 134.5, -0.325)
                    parts["west"].append(piece & split)
                    parts["east"].append(piece - split)
            elif code == "RUS":
                if x < 720:  # Beyond the antimeridian
                    parts["pacific"].append(piece)
                else:
                    urals = west_of(901.2, 52.1, 0.368)
                    far_east = west_of(1071.5, 36.7, 0.772)
                    parts["russia"].append(piece & urals)
                    parts["siberia"].append((piece - urals) & far_east)
                    parts["pacific"].append(piece - far_east)
            elif code == "CHN":
                northeast = geo.box(1100, 90, 1230, 172.4) - west_of(1126.4, 123.9, 0.5)
                parts["mongolia"].append(piece & northeast)
                parts["china"].append(piece - northeast)
            elif code == "FRA" and x < 600:
                parts["orinoco" if y > 300 else "caribbean"].append(piece)
            elif code == "FRA" and y > 300:
                parts["cape"].append(piece)
            else:
                parts[codes[code]].append(piece)
    return {name: geo.union_all(pieces) for name, pieces in parts.items()}


def contours(source):
    # Node once on a shared grid so that all neighboring polygons agree on
    # the position of each junction, even at a split within a country.
    borders = geo.union_all([p.boundary for p in source.values()], grid_size=0.01)
    cells = list(geo.get_parts(geo.polygonize([borders])))
    provinces = list(source)
    shapes = list(source.values())
    geo.prepare(shapes)
    tree = geo.STRtree(shapes)
    parts = defaultdict(list)
    for cell in cells:
        if cell.area < 1.5:
            continue
        point = cell.representative_point()
        for i in tree.query(point):
            if shapes[i].contains(point):
                parts[provinces[i]].append(geo.Polygon(cell.exterior))
                break
    return [geo.union_all(parts[k]) for k in provinces]


def cut(pt, q, radius):
    t = radius / math.dist(pt, q)
    return tuple(x + (y - x) * t for x, y in zip(pt, q))


def soften(shapes):
    # Round corners once on the full network. A junction must stay put.
    # Limit each cut by the nearest nonincident edge, including other islands.
    adjacent = defaultdict(set)
    for ring in geo.get_rings(geo.get_parts(shapes)):
        points = list(ring.coords)
        for a, b in itertools.pairwise(points):
            adjacent[a].add(b)
            adjacent[b].add(a)
    segments = [(a, b) for a, neighbors in adjacent.items() for b in neighbors if a < b]
    edges = geo.linestrings(segments)
    tree = geo.STRtree(edges)
    corners = {}
    for pt, neighbors in adjacent.items():
        if len(neighbors) != 2:
            continue
        a, b = sorted(neighbors)
        radius = min(1.0, 0.34 * min(math.dist(pt, a), math.dist(pt, b)))
        point = geo.Point(pt)
        for i in tree.query(point, predicate="dwithin", distance=radius * 2):
            if pt not in segments[i]:
                radius = min(radius, geo.distance(point, edges[i]) * 0.42)
        if radius < 0.055:
            continue

        left, right = cut(pt, a, radius), cut(pt, b, radius)
        mid = tuple((x + 2 * y + z) * 0.25 for x, y, z in zip(left, pt, right))
        bend = math.dist(mid, pt)
        if bend > 0.035:
            corners[pt] = (a, [left, mid, right] if bend > 0.16 else [left, right])

    def smooth(ring):
        coords = list(ring.coords)[:-1]
        vertices = []
        for i, pt in enumerate(coords):
            if pt not in corners:
                vertices.append(pt)
            else:
                prev, curve = corners[pt]
                vertices.extend(curve if coords[i - 1] == prev else reversed(curve))
        return geo.Polygon([(round(x, 2), round(y, 2)) for x, y in vertices])

    return [
        geo.MultiPolygon([smooth(part.exterior) for part in geo.get_parts(land)])
        for land in shapes
    ]


def triangulate(island, overview):
    # Precompute triangles. Using a single ring for both the client and the
    # terrain bake keeps political fills, picking, and the painted shore aligned.
    assert not island.interiors
    border = list(geo.orient_polygons(island).exterior.coords)[:-1]
    indices = {point: i for i, point in enumerate(border)}
    triangles = geo.constrained_delaunay_triangles(island)
    faces = [
        indices[p] for tri in triangles.geoms for p in list(tri.exterior.coords)[:3]
    ]
    assert len(faces) == 3 * (len(border) - 2)
    # Keep just the indices of surviving vertices at world scale. Neighboring
    # provinces agree on this subset because the whole coverage was simplified.
    coarse = [
        indices[p] for p in list(geo.orient_polygons(overview).exterior.coords)[:-1]
    ]
    return {"border": border, "faces": faces, "overview": coarse}


def mark_frontiers(board):
    # A boundary is shared if the same edge runs backwards in a second ring.
    # Store consecutive ranges instead of a neighbor id on every vertex.
    owners = {}
    for i, region in enumerate(board):
        for piece in region["pieces"]:
            pts = piece["border"]
            for a, b in itertools.pairwise(pts + pts[:1]):
                assert (a, b) not in owners
                owners[a, b] = i
    for region in board:
        for piece in region["pieces"]:
            pts = piece["border"]
            neighbors = (
                owners.get((b, a)) for a, b in itertools.pairwise(pts + pts[:1])
            )
            start = 0
            for neighbor, group in itertools.groupby(neighbors):
                end = start + sum(1 for _ in group)
                if neighbor is not None:
                    piece.setdefault("frontiers", []).append([start, end, neighbor])
                start = end


def build(features):
    source = provinces(features)
    # Simplify the coverage together. Independent simplification can create
    # two different versions of the same border.
    shapes = soften(geo.coverage_simplify(contours(source), 0.60))
    assert all(geo.is_valid(shapes)) and geo.coverage_is_valid(shapes)
    ocean_holes = [h for poly in geo.union_all(shapes).geoms for h in poly.interiors]
    assert len(ocean_holes) == 1 and geo.Polygon(ocean_holes[0]).contains(
        geo.Point(902, 160)
    ), "Only the Caspian should be enclosed"
    small = geo.coverage_simplify(shapes, 0.8)
    assert geo.coverage_is_valid(small)
    regions = dict(zip(source, zip(shapes, small)))
    board = []
    for name, pin in PINS.items():
        shape, preview = regions[name]
        assert shape.contains(geo.Point(pin)), name
        board.append(
            {
                "id": name,
                "pin": pin,
                "pieces": [
                    triangulate(p, q)
                    for p, q in zip(shape.geoms, preview.geoms, strict=True)
                ],
            }
        )
    mark_frontiers(board)
    return board


if __name__ == "__main__":
    import hashlib
    import sys

    data = Path(sys.argv[1]).read_bytes()
    if (
        hashlib.sha256(data).hexdigest()
        != "3e458fc036ad0a66411f2c1e6cac49c5d7bfb81cb1123bc513b22511a2b7fdeb"
    ):
        raise SystemExit(
            "Expected Natural Earth 5.1.2, ne_50m_admin_0_countries.geojson"
        )
    output = Path("client/src/conquest/atlas/world.json")
    board = build(json.loads(data)["features"])
    dumps = lambda obj: json.dumps(obj, separators=(",", ":"))
    rows = []
    for region in board:
        pieces = region.pop("pieces")
        rows.append(
            "  "
            + dumps(region)[:-1]
            + ',"pieces":[\n    '
            + ",\n    ".join(map(dumps, pieces))
            + "\n  ]}"
        )
    output.write_text("[\n" + ",\n".join(rows) + "\n]\n")
