//! A grove and a quarry for each capital, at different bearings but at
//! comparable distances and with room to employ a full crew inside the city.

use super::{
    forest_offsets, mountain_offsets, spawn_forest, spawn_mountain, spawn_resource, GameData,
    SplitMix, START_FOREST, START_MOUNTAIN,
};
use bevy_ecs::world::World;
use shared::{
    claim_nodes, distance, footprint_tiles, squares_overlap, BuildingDef, BuildingType, EntityId,
    GameMap, MapKind, Placement, ResourceType, Terrain,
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

/// Sixteen bearings without trigonometry. The centres stay between 10.5
/// and 10.8 tiles out, whether the deposit lies on an axis or a diagonal.
fn bearing(i: usize) -> Point {
    let (x, z) = [(10.5, 0.), (10., 4.), (7.5, 7.5), (4., 10.)][i % 4];
    match i / 4 {
        0 => (x, z),
        1 => (-z, x),
        2 => (-x, -z),
        _ => (z, -x),
    }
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
    // A 3×3 building fits flush against each face of the starting 5×5.
    // The corner of its exclusion zone for a peak is (7,3), just under
    // 7.625 tiles away. Keep citizens and the first few roads clear too.
    let inner = if quarry { 7.625 } else { 7.25 };
    // Step by five so a failed coastal candidate tries a different shore.
    for attempt in 0..64 {
        let i = (first + 5 * attempt) % 16;
        // A quarter turn or more leaves room to build between the two.
        if avoid.is_some_and(|other| !(4..=12).contains(&i.abs_diff(other))) {
            continue;
        }
        let (dx, dz) = bearing(i);
        // Don't hide the city behind tall peaks in the foreground.
        if quarry && dx + dz < 0.0 && (dx - dz).abs() < 6.0 {
            continue;
        }
        let (cx, cz) = (start.0 + dx, start.1 + dz);
        let mut nodes = if quarry {
            mountain_offsets(rng, START_MOUNTAIN)
        } else {
            forest_offsets(rng, START_FOREST)
        };
        // Recenter the actual stand, so a lopsided cluster doesn't change
        // the distance a player has to walk.
        let n = nodes.len() as f32;
        let x = cx - nodes.iter().map(|p| p.0).sum::<f32>() / n;
        let z = cz - nodes.iter().map(|p| p.1).sum::<f32>() / n;
        for p in &mut nodes {
            *p = (p.0 + x, p.1 + z);
        }
        let dry = |&(x, z): &Point, margin: u32| {
            footprint_tiles(resource.footprint() + margin * 2, x, z)
                .all(|(tx, tz)| map.terrain(tx, tz) == Terrain::Land)
        };
        let size = nodes.len();
        nodes.retain(|p| {
            // Even an off-centre range can have a peak directly in front
            // of the city. In the isometric view the tallest peak reaches
            // ten half-tile steps up, and the city apron needs four more.
            let (dx, dz) = (p.0 - start.0, p.1 - start.1);
            if quarry && (dx - dz).abs() < 5.0 && (-14.0..0.0).contains(&(dx + dz)) {
                return false;
            }
            (inner..=14.75).contains(&distance(start.0, start.1, p.0, p.1)) && dry(p, 0)
        });
        // Leave three more tiles of dry land by every node so that
        // the deposits never use up a shoreline suited to a dockyard.
        let room = nodes.len() == size && nodes.iter().all(|p| dry(p, 3));
        let works = nodes.len() == size && full_crew(map, start, (cx, cz), workplace, &nodes);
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
    for dx in -5..=5 {
        for dz in -5..=5 {
            let x = centre.0.round() + dx as f32;
            let z = centre.1.round() + dz as f32;
            if !(5.5..=10.5).contains(&distance(start.0, start.1, x, z))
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
                let map = GameMap::generate_with_opening(kind, 7, 256, 8, opening);
                for (seat, &start) in map.starts().iter().enumerate() {
                    let mut rng = SplitMix(map.terrain_digest() ^ seat as u64);
                    let (a, peaks) = choose(&map, start, mine, None, &mut rng);
                    let (b, trees) = choose(&map, start, camp, Some(a), &mut rng);
                    pairs.insert((a, b));
                    assert!((4..=12).contains(&a.abs_diff(b)));
                    assert_eq!(peaks.len(), START_MOUNTAIN);
                    assert_eq!(trees.len(), START_FOREST);
                    for &(x, z) in &peaks {
                        let (dx, dz) = (x - start.0, z - start.1);
                        assert!((dx - dz).abs() >= 5. || !(-14.0..0.0).contains(&(dx + dz)));
                    }
                    for (nodes, kind) in
                        [(&peaks, ResourceType::Stone), (&trees, ResourceType::Wood)]
                    {
                        for &(x, z) in nodes {
                            assert!((7.25..=14.75).contains(&distance(start.0, start.1, x, z)));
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
