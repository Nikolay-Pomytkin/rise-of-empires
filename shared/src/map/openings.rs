//! Pick capitals on the finished terrain. Moving the start must never fill a
//! channel, erase an island or block a river.

use super::{
    coastal, fairest, uneven_land, unfairness, GameMap, LandRegions, MapKind, Opening, Rng,
    Terrain, LAND_STEP, START_ROOM, START_SPACING,
};
use crate::{coast_side, BORDER_RADIUS};

fn largest(regions: &LandRegions) -> u32 {
    regions
        .sizes()
        .into_iter()
        .enumerate()
        .max_by_key(|&(_, size)| size)
        .map_or(0, |(i, _)| i as u32 + 1)
}

fn requires_ships(kind: MapKind) -> bool {
    matches!(
        kind,
        MapKind::Islands | MapKind::EastWest | MapKind::NorthSouth
    )
}

/// Approximate distances in thirds of a tile. A step costs 3 across an
/// edge, 4 across a corner, never more than sqrt(10) per tile as the crow
/// flies. Two linear scans suffice. Skip water to avoid measuring across
/// channels to harbours. Nothing farther than 85 tiles matters here.
fn distances(map: &GameMap, sites: &mut [u8]) {
    let side = map.side;
    for backwards in [false, true] {
        // Scan from opposing corners. The previous row and column are
        // already populated when we visit the next tile.
        for n in 0..sites.len() {
            let i = if backwards { sites.len() - 1 - n } else { n };
            if map.tiles[i] == Terrain::Water {
                continue;
            }
            let col = n % side;
            let mut d = sites[i];
            if col > 0 {
                let j = if backwards { i + 1 } else { i - 1 };
                d = d.min(sites[j].saturating_add(3));
            }
            if n >= side {
                let j = if backwards { i + side } else { i - side };
                d = d.min(sites[j].saturating_add(3));
                if i % side > 0 {
                    d = d.min(sites[j - 1].saturating_add(4));
                }
                if i % side + 1 < side {
                    d = d.min(sites[j + 1].saturating_add(4));
                }
            }
            sites[i] = d;
        }
    }
}

fn coords(map: &GameMap, i: usize) -> (i32, i32) {
    (
        (i % map.side) as i32 - map.half,
        (i / map.side) as i32 - map.half,
    )
}

/// Measure to legal 3×3 dockyard sites. A pond might be closer but
/// wouldn't give ships access to the main body of water.
fn harbours(map: &GameMap, shore: &[u8]) -> Vec<u8> {
    let water = map.regions(Terrain::Water);
    let sea = largest(&water);
    let mut harbour = vec![u8::MAX; shore.len()];
    for (i, &d) in shore.iter().enumerate() {
        // A dry 3×3 with water against a face is two tiles from water
        // (or two and one across if only a corner touches it).
        if !(6..=7).contains(&d) {
            continue;
        }
        let (x, z) = coords(map, i);
        if x.abs().max(z.abs()) + 3 > map.half {
            continue;
        }
        if let Some(side) = coast_side(map, 3, x as f32, z as f32) {
            let (dx, dz) = side.step();
            if water.at((x + 2 * dx) as f32, (z + 2 * dz) as f32) == Some(sea) {
                harbour[i] = 0;
            }
        }
    }
    distances(map, &mut harbour);
    harbour
}

// Full-sized maps have plenty of preferred sites. Smaller maps used by
// tests may have space for only part of a starting city or its borders.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Site {
    Cramped(i32),
    Dry(i32),
    Inland,
    WithinReach,
    Preferred,
}

/// The naval layouts already have one assigned island per empire or
/// alternate sides of a strait. Elsewhere everyone starts on the mainland.
/// `fair` draws several sets and keeps the fairest.
pub(super) fn starts(
    map: &GameMap,
    seed: u64,
    players: usize,
    opening: Opening,
    fair: bool,
) -> Vec<(f32, f32)> {
    let inland = opening == Opening::Inland;
    let naval = requires_ships(map.kind);
    let mut shore: Vec<u8> = map
        .tiles
        .iter()
        .map(|t| if *t == Terrain::Water { 0 } else { u8::MAX })
        .collect();
    distances(map, &mut shore);
    let ports = (!inland || naval).then(|| harbours(map, &shore));
    let land = map.land_regions();
    let mainland = largest(&land);
    let mut rng = Rng(seed ^ 0x6361_7069_7461_6c73);
    let mut candidates = Vec::new();

    // Sample inland loosely. Waterside has a very narrow band to search.
    let step = if inland && map.half >= 64 { 3 } else { 1 };
    for row in (0..map.side).step_by(step) {
        for col in (0..map.side).step_by(step) {
            let i = row * map.side + col;
            let region = land.regions[i];
            if shore[i] == 0 || (!naval && region != mainland) {
                continue;
            }
            let (x, z) = coords(map, i);
            let edge = map.half - x.abs().max(z.abs());
            let room = shore[i] as i32;
            let port = ports.as_ref().map_or(0, |p| p[i]) as i32;
            // A radius of 14 can reach at most 44 thirds. A dockyard
            // at 54 thirds (at most 19.1 tiles) fits the starting border.
            let dry = edge >= START_ROOM as i32 && room >= 45;
            let site = if !dry {
                Site::Cramped(room.min(3 * edge))
            } else if inland {
                // On the naval maps one new city must be enough to
                // reach a dock. A 96-third route is at most 34 tiles.
                // Aim for 31–36 tiles from water there, 42–59 elsewhere.
                let ideal = if naval {
                    (98..=104).contains(&room) && port <= 96
                } else {
                    (135..=168).contains(&room)
                };
                if ideal && edge >= 42 {
                    Site::Preferred
                } else if room >= 80 && port <= 102 {
                    Site::WithinReach
                } else if room > 3 * BORDER_RADIUS as i32 + 4 {
                    Site::Inland
                } else {
                    Site::Dry(room)
                }
            } else if port <= 54 && coastal(&|x, z| map.is_land(x, z), x as f32, z as f32) {
                Site::Preferred
            } else if port <= 54 {
                Site::WithinReach
            } else {
                Site::Dry(room)
            };
            // On tiny fixtures, favour the most room that actually fits.
            if site >= Site::Inland || map.half < 96 || (naval && inland) {
                candidates.push((region, x, z, site));
            }
        }
    }
    // Farthest-point sampling with a little variation. Stop rewarding
    // distance once already half a map apart, to avoid always picking
    // the outermost corners.
    let spread_cap = map.half * map.half;
    let variation = (spread_cap / 8).max(1) as u64;
    let mut draw = || {
        let mut chosen: Vec<(i32, i32)> = Vec::with_capacity(players);
        for seat in 0..players {
            let home = map
                .starts
                .get(seat)
                .and_then(|&(x, z)| land.at(x, z))
                .unwrap_or(mainland);
            let best = candidates
                .iter()
                .filter(|&&(region, ..)| region == home)
                .max_by_key(|&&(_, x, z, site)| {
                    let gap = chosen
                        .iter()
                        .map(|&(a, b)| (x - a) * (x - a) + (z - b) * (z - b))
                        .min()
                        .unwrap_or(i32::MAX);
                    let spacing = START_SPACING as i32;
                    let spread = gap.min(spread_cap);
                    let jitter = (rng.next() % variation) as i32;
                    (
                        gap > 0,
                        site >= Site::Dry(0),
                        gap >= spacing * spacing,
                        site,
                        spread + jitter,
                    )
                });
            let pos = best
                .map(|&(_, x, z, ..)| (x, z))
                .or_else(|| {
                    land.regions
                        .iter()
                        .position(|&r| r == home)
                        .map(|i| coords(map, i))
                })
                .unwrap_or((0, 0));
            chosen.push(pos);
        }
        chosen
            .into_iter()
            .map(|(x, z)| (x as f32, z as f32))
            .collect::<Vec<_>>()
    };
    if !fair {
        return draw();
    }
    let sample: Vec<((f32, f32), u32)> = (0..map.side)
        .step_by(LAND_STEP)
        .flat_map(|row| (0..map.side).step_by(LAND_STEP).map(move |col| (row, col)))
        .map(|(row, col)| (row * map.side + col, land.regions[row * map.side + col]))
        .filter(|&(_, region)| region != 0)
        .map(|(i, region)| {
            let (x, z) = coords(map, i);
            ((x as f32, z as f32), region)
        })
        .collect();
    fairest(draw, |drawn| {
        let home = |&(x, z): &(f32, f32)| ((x, z), land.at(x, z).unwrap_or(0));
        let starts: Vec<_> = drawn.iter().map(home).collect();
        unfairness(drawn) + uneven_land(&starts, &sample)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::footprint_tiles;

    const HALF: i32 = 256;

    // Check the actual grid footprints independently of the distance
    // approximation used by the generator. For naval Inland, test a
    // second city halfway from the capital to each possible dock.
    fn has_port(
        map: &GameMap,
        x: i32,
        z: i32,
        expand: bool,
        water: &LandRegions,
        sea: u32,
    ) -> bool {
        let in_claim = |cx: i32, cz: i32, size, tx: i32, tz: i32| {
            footprint_tiles(size, tx as f32, tz as f32).all(|(a, b)| {
                map.terrain(a, b) == Terrain::Land
                    && (a - cx) * (a - cx) + (b - cz) * (b - cz)
                        <= (BORDER_RADIUS * BORDER_RADIUS) as i32
            })
        };
        let range = if expand { 40 } else { 22 };
        for a in x - range..=x + range {
            for b in z - range..=z + range {
                if map.terrain(a, b) != Terrain::Land
                    || !crate::Side::ALL.iter().any(|side| {
                        let (dx, dz) = side.step();
                        map.terrain(a + 2 * dx, b + 2 * dz) == Terrain::Water
                    })
                {
                    continue;
                }
                let (cx, cz) = if expand {
                    ((x + a) / 2, (z + b) / 2)
                } else {
                    (x, z)
                };
                if !in_claim(x, z, 5, cx, cz) || !in_claim(cx, cz, 3, a, b) {
                    continue;
                }
                if let Some(side) = coast_side(map, 3, a as f32, b as f32) {
                    let (dx, dz) = side.step();
                    if water.at((a + 2 * dx) as f32, (b + 2 * dz) as f32) == Some(sea) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn sample(kind: MapKind, seed: u64, players: usize, opening: Opening, fair: bool) -> Vec<i32> {
        let mut ranges = Vec::new();
        let lay_out = |opening| GameMap::lay_out(kind, seed, HALF, players, opening, fair);
        let map = lay_out(opening);
        let naval = requires_ships(kind);
        let land = map.land_regions();
        let mainland = largest(&land);
        let old = naval.then(|| lay_out(Opening::Waterside));
        let water = map.regions(Terrain::Water);
        let sea = largest(&water);
        assert_eq!(map.starts.len(), players);
        for (seat, &(x, z)) in map.starts.iter().enumerate() {
            let message = format!(
                "{kind:?} {opening:?}, seed {seed}, fair {fair}, {players} players, seat {seat} ({x},{z})"
            );
            let home = old.as_ref().map_or(Some(mainland), |coastal| {
                let (x, z) = coastal.starts[seat];
                land.at(x, z)
            });
            assert_eq!(land.at(x, z), home, "{message}");
            if !fair && matches!(kind, MapKind::EastWest | MapKind::NorthSouth) {
                let across = if kind == MapKind::EastWest {
                    x - z
                } else {
                    x + z
                };
                assert_eq!(across < 0., seat % 2 == 0, "{message}");
            }
            for &(a, b) in &map.starts[..seat] {
                assert!(
                    (x - a) * (x - a) + (z - b) * (z - b) >= START_SPACING * START_SPACING,
                    "{message}"
                );
            }
            let (x, z) = (x as i32, z as i32);
            let mut gap = 10000;
            for dx in -72..=72 {
                for dz in -72..=72 {
                    if map.terrain(x + dx, z + dz) == Terrain::Water {
                        gap = gap.min(dx * dx + dz * dz);
                    }
                }
            }
            ranges.push((gap as f32).sqrt() as i32);
            assert!(gap > 14 * 14, "{message} water at {gap}");
            if opening == Opening::Inland {
                assert!(gap > 22 * 22, "{message} water at {gap}");
            } else {
                assert!(
                    coastal(&|x, z| map.is_land(x, z), x as f32, z as f32),
                    "{message}"
                );
            }
            if naval || opening == Opening::Waterside {
                let expand = opening == Opening::Inland;
                assert!(
                    has_port(&map, x, z, expand, &water, sea),
                    "{message} has no port"
                );
            }
        }
        ranges
    }

    // The existing naval Waterside layouts bypass this module entirely, but
    // for the fair starts of the maps with two lands.
    fn cases() -> impl Iterator<Item = (MapKind, Opening, bool)> {
        let all = MapKind::CHOICES.into_iter().flat_map(|kind| {
            [Opening::Inland, Opening::Waterside]
                .into_iter()
                .flat_map(move |opening| [false, true].map(|fair| (kind, opening, fair)))
        });
        all.filter(|&(kind, opening, fair)| {
            opening == Opening::Inland
                || !requires_ships(kind)
                || (fair && kind != MapKind::Islands)
        })
    }

    #[test]
    fn starts_leave_building_room_and_access_to_navigable_water() {
        for (kind, opening, fair) in cases() {
            sample(kind, 23, 8, opening, fair);
        }
    }

    #[test]
    fn tiny_maps_degrade_gracefully() {
        for half in [1, 10, 32, 64] {
            for (kind, opening, fair) in cases() {
                let map = GameMap::lay_out(kind, 9, half, 8, opening, fair);
                assert_eq!(map.starts.len(), 8);
                if map.tiles.contains(&Terrain::Land) {
                    for &(x, z) in &map.starts {
                        assert!(map.is_land(x, z), "{kind:?} {half} {opening:?} ({x},{z})");
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "exercise every player count across 105 full-size seeds"]
    fn opening_sweep() {
        for (kind, opening, fair) in cases() {
            let mut ranges: Vec<_> = (0..105)
                .flat_map(|seed| sample(kind, seed, 2 + seed as usize % 7, opening, fair))
                .collect();
            ranges.sort_unstable();
            eprintln!(
                "{kind:?} {opening:?} fair {fair}  {} starts min {} median {} max {}",
                ranges.len(),
                ranges[0],
                ranges[ranges.len() / 2],
                ranges[ranges.len() - 1]
            );
        }
    }
}
