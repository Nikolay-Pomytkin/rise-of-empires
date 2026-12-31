//! A grove near each capital and a ridge straddling the city limit.
//! Both must have room for a fully staffed workplace on the town side.

use super::{
    forest_offsets, spawn_forest, spawn_mountain, spawn_resource, GameData, SplitMix, START_FOREST,
    START_MOUNTAIN,
};
use bevy_ecs::world::World;
use shared::{
    claim_nodes, distance, footprint_tiles, squares_overlap, BuildingDef, BuildingType, EntityId,
    GameMap, Geography, MapKind, Placement, ResourceType, Terrain, BORDER_RADIUS, CITY_RADIUS,
};

type Point = (f32, f32);

pub(super) fn resources(
    world: &mut World,
    map: &GameMap,
    start: Point,
    rng: &mut SplitMix,
) -> (Vec<EntityId>, Vec<EntityId>) {
    // Scripted lessons on Open rely on the original landmarks.
    if map.kind() == MapKind::Open {
        let (sx, sz) = start;
        let forest = spawn_forest(world, map, (sx - 8.0, sz - 7.0), START_FOREST, rng);
        let stone = spawn_mountain(world, map, (sx + 8.0, sz + 8.0), START_MOUNTAIN, rng);
        return (forest, stone);
    }
    let defs = &world.resource::<GameData>().building_defs;
    let mine = defs.for_type(BuildingType::Mine).unwrap();
    let camp = defs.for_type(BuildingType::LumberCamp).unwrap();
    let peaks = choose(map, start, mine, None, rng);
    let trees = choose(map, start, camp, Some(peaks.0), rng);
    // Trees first, to preserve the order of node IDs.
    let mut plant = |kind, positions: Vec<Point>| {
        positions
            .into_iter()
            .map(|(x, z)| spawn_resource(world, kind, x, z))
            .collect()
    };
    (
        plant(ResourceType::Wood, trees.1),
        plant(ResourceType::Stone, peaks.1),
    )
}

/// Sixteen bearings without trigonometry. Groves use this distance as is.
fn bearing(i: usize) -> Point {
    let (x, z) = [(10.5, 0.), (10., 4.), (7.5, 7.5), (4., 10.)][i % 4];
    match i / 4 {
        0 => (x, z),
        1 => (-z, x),
        2 => (-x, -z),
        _ => (z, -x),
    }
}

// Saves and replays regenerate the resources from their recorded geography.
fn ridge_radius(map: &GameMap) -> f32 {
    match map.geography() {
        Geography::Original | Geography::Varied => BORDER_RADIUS,
        Geography::CityMines => CITY_RADIUS,
    }
}

/// Lay one foothill just inside the ring and the rest of the
/// range across the boundary. Stagger the back row to leave a valley
/// for the mine on the home side. Mirror and jitter each range.
fn ridge(start: Point, direction: Point, radius: f32, rng: &mut SplitMix) -> Vec<Point> {
    let len = distance(0., 0., direction.0, direction.1);
    let (ux, uz) = (direction.0 / len, direction.1 / len);
    let side = if rng.next() & 1 == 0 { 1. } else { -1. };
    let mut jitter = || (rng.next() % 1001) as f32 / 1000. - 0.5;
    // Depth from the border and distance along it, in tiles.
    let rows: [Point; START_MOUNTAIN] = [
        (-1.40, -3.70),
        (1.80, -1.70),
        (1.95, 1.35),
        (1.50, 4.45),
        (3.55, -3.70),
        (3.95, -0.10),
    ];
    rows.into_iter()
        .map(|(depth, along)| {
            let r = radius + depth + 0.6 * jitter();
            let t = side * (along + 0.9 * jitter());
            (start.0 + r * ux - t * uz, start.1 + r * uz + t * ux)
        })
        .collect()
}

fn choose(
    map: &GameMap,
    start: Point,
    workplace: &BuildingDef,
    avoid: Option<usize>,
    rng: &mut SplitMix,
) -> (usize, Vec<Point>) {
    let quarry = workplace.building_type == BuildingType::Mine;
    let resource = if quarry {
        ResourceType::Stone
    } else {
        ResourceType::Wood
    };
    let first = (rng.next() % 16) as usize;
    let mut fallback = (first, Vec::new());
    // Step by five so a failed coastal candidate tries a different shore.
    for attempt in 0..64 {
        let i = (first + 5 * attempt) % 16;
        // A quarter turn or more leaves room to build between the two.
        if avoid.is_some_and(|other| !(4..=12).contains(&i.abs_diff(other))) {
            continue;
        }
        let (dx, dz) = bearing(i);
        // Avoid projecting the near side of a tall ridge over the approach
        // to the capital at the bottom of the isometric view.
        if quarry && dx + dz < 0. && (dx - dz).abs() < 6. {
            continue;
        }
        let mut nodes = if quarry {
            ridge(start, (dx, dz), ridge_radius(map), rng)
        } else {
            let mut trees = forest_offsets(rng, START_FOREST);
            let n = trees.len() as f32;
            let x = start.0 + dx - trees.iter().map(|p| p.0).sum::<f32>() / n;
            let z = start.1 + dz - trees.iter().map(|p| p.1).sum::<f32>() / n;
            for p in &mut trees {
                *p = (p.0 + x, p.1 + z);
            }
            trees
        };
        let dry = |&(x, z): &Point, margin: u32| {
            footprint_tiles(resource.footprint() + margin * 2, x, z)
                .all(|(tx, tz)| map.terrain(tx, tz) == Terrain::Land)
        };
        let size = nodes.len();
        nodes.retain(|p| {
            let d = distance(start.0, start.1, p.0, p.1);
            let clear = if quarry {
                // Two capitals placed fifty tiles apart can otherwise
                // share peaks, or obstruct the other player's mine.
                map.starts().iter().all(|&other| {
                    other == start || distance(other.0, other.1, p.0, p.1) > BORDER_RADIUS + 7.
                })
            } else {
                (7.25..=14.75).contains(&d)
            };
            clear && dry(p, 0)
        });
        // Leave three more tiles of dry land by every node so that
        // the deposits never use up a shoreline suited to a dockyard.
        let room = nodes.len() == size && nodes.iter().all(|p| dry(p, 3));
        let scale = if quarry {
            (ridge_radius(map) - 2.) / distance(0., 0., dx, dz)
        } else {
            1.
        };
        let site = (start.0 + dx * scale, start.1 + dz * scale);
        let works = nodes.len() == size && full_crew(map, start, site, workplace, &nodes);
        if room && works {
            return (i, nodes);
        }
        // On a cramped fixture map, prefer a working site over the shore
        // margin. Keep the centre and workers clear even if only part fits.
        if works || nodes.len() > fallback.1.len() {
            fallback = (i, nodes);
        }
    }
    fallback
}

/// Test a site on the town side of the stand with the same reach and
/// worker accessibility rules that apply when the building is ordered.
fn full_crew(
    map: &GameMap,
    start: Point,
    centre: Point,
    workplace: &BuildingDef,
    nodes: &[Point],
) -> bool {
    let Placement::NearResource {
        resource, radius, ..
    } = workplace.placement
    else {
        return false;
    };
    let work = workplace.work.unwrap();
    let half = resource.solid_half();
    let solids: Vec<_> = nodes.iter().map(|&(x, z)| (x, z, half)).collect();
    let free = nodes
        .iter()
        .enumerate()
        .map(|(i, &(x, z))| (EntityId(i as u64), x, z));
    let count = nodes.len().min(work.slots as usize);
    let quarry = resource == ResourceType::Stone;
    let reach = if quarry { 2 } else { 5 };
    for dx in -reach..=reach {
        for dz in -reach..=reach {
            let x = centre.0.round() + dx as f32;
            let z = centre.1.round() + dz as f32;
            let valid = if quarry {
                // A city counts the building centre. The whole footprint
                // still needs dry, owned ground.
                distance(start.0, start.1, x, z) <= ridge_radius(map)
                    && footprint_tiles(workplace.footprint, x, z).all(|(u, v)| {
                        distance(start.0, start.1, u as f32, v as f32) <= BORDER_RADIUS
                            && map.terrain(u, v) == Terrain::Land
                    })
            } else {
                (5.5..=10.5).contains(&distance(start.0, start.1, x, z))
            };
            if !valid
                || nodes.iter().any(|&(a, b)| {
                    squares_overlap(x, z, workplace.footprint, a, b, resource.footprint())
                })
                || nodes
                    .iter()
                    .filter(|&&(a, b)| distance(x, z, a, b) <= radius)
                    .count()
                    < count
            {
                continue;
            }
            let claims = claim_nodes(
                map,
                (x, z),
                radius,
                work.slots,
                free.clone(),
                half,
                &solids,
                work.workers_per_node,
            );
            if shared::NodeClaim::spots(&claims).count() == count * work.workers_per_node as usize {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::Opening;
    use std::collections::BTreeSet;

    #[test]
    fn capitals_vary_the_bearings_but_keep_an_open_centre() {
        let defs = GameData::default().building_defs;
        let mine = defs.for_type(BuildingType::Mine).unwrap();
        let camp = defs.for_type(BuildingType::LumberCamp).unwrap();
        let mut pairs = BTreeSet::new();
        for kind in MapKind::CHOICES {
            for opening in [Opening::Inland, Opening::Waterside] {
                let map = GameMap::lay_out(kind, 7, 256, 8, opening, true);
                for (seat, &start) in map.starts().iter().enumerate() {
                    let mut rng = SplitMix(map.terrain_digest() ^ seat as u64);
                    let (a, peaks) = choose(&map, start, mine, None, &mut rng);
                    let (b, trees) = choose(&map, start, camp, Some(a), &mut rng);
                    pairs.insert((a, b));
                    assert!((4..=12).contains(&a.abs_diff(b)));
                    assert_eq!(peaks.len(), START_MOUNTAIN);
                    assert_eq!(trees.len(), START_FOREST);
                    let radius = |&(x, z): &Point| distance(start.0, start.1, x, z);
                    assert!((CITY_RADIUS - 2.0..CITY_RADIUS).contains(&radius(&peaks[0])));
                    assert!(peaks[1..]
                        .iter()
                        .all(|p| (CITY_RADIUS + 1.0..CITY_RADIUS + 5.0).contains(&radius(p))));
                    assert!(trees.iter().all(|p| (7.25..=14.75).contains(&radius(p))));
                    for (nodes, kind) in
                        [(&peaks, ResourceType::Stone), (&trees, ResourceType::Wood)]
                    {
                        for &(x, z) in nodes {
                            assert!(footprint_tiles(kind.footprint() + 6, x, z)
                                .all(|(u, v)| map.terrain(u, v) == Terrain::Land));
                        }
                    }
                }
            }
        }
        assert!(pairs.len() >= 32, "only {} distinct layouts", pairs.len());
    }
}
