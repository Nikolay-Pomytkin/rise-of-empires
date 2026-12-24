//! The finish of a road is local presentation data. Keep the routes the
//! planner actually took, including the portions reused by later buildings.
use std::collections::{BTreeMap, VecDeque};

use shared::{
    footprint_tiles, BuildingType, GameMap, RoadInputs, RoadNetwork, RoadSite, Territory,
};

type Tile = (i32, i32);
pub(crate) type Streets = BTreeMap<Tile, Finish>;

/// In increasing order of priority where two approaches share a tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Finish {
    /// Worn ground around rural buildings still carries the speed bonus.
    #[default]
    Yard,
    Lane,
    /// Paved perimeter, including the sides away from the entrance.
    Court,
    Street,
}

pub(super) fn paved(kind: BuildingType) -> bool {
    use BuildingType::*;
    !matches!(kind, Farm | LumberCamp | Mine | OilWell | Wall | Gate)
}

/// The roads, worked out after the ones there were `before`, and how each
/// tile of them is finished.
pub(super) fn layout(
    before: &RoadNetwork,
    map: &GameMap,
    territory: &Territory,
    inputs: RoadInputs,
    kinds: &BTreeMap<u64, BuildingType>,
) -> (RoadNetwork, Streets) {
    let mut finishes = Streets::new();
    let mut arrivals = BTreeMap::new();
    let sites: Vec<_> = inputs
        .sites()
        .iter()
        .copied()
        .filter(|s| s.finished && s.barrier == shared::Barrier::None)
        .collect();
    let roads = RoadNetwork::compute_after(before, map, territory, inputs, |id, tile| {
        let finish = match id {
            Some(id) if paved(kinds[&id]) => Finish::Street,
            Some(id) => {
                // Routes start at the destination. Keep the first tile so a
                // passing road cannot steal the lane to a rural entrance.
                arrivals.entry(id).or_insert(tile);
                Finish::Lane
            }
            None => Finish::Lane, // Intercity caravan route.
        };
        let entry = finishes.entry(tile).or_default();
        *entry = (*entry).max(finish);
    });
    for site in sites {
        finish_perimeter(
            &roads,
            &mut finishes,
            site,
            kinds[&site.id],
            arrivals.get(&site.id).copied(),
        );
    }
    (roads, finishes)
}

/// Follow the existing road tiles around each finished lot. Touching
/// buildings share an outer ring and any space beyond it stays open.
fn finish_perimeter(
    roads: &RoadNetwork,
    finishes: &mut Streets,
    site: RoadSite,
    kind: BuildingType,
    arrival: Option<Tile>,
) {
    let mut tiles = footprint_tiles(site.footprint, site.x, site.z);
    let Some((x0, z0)) = tiles.next() else { return };
    let (x1, z1) = tiles.last().unwrap_or((x0, z0));
    let ring = |(x, z): Tile| {
        (x0 - 1..=x1 + 1).contains(&x)
            && (z0 - 1..=z1 + 1).contains(&z)
            && (x < x0 || x > x1 || z < z0 || z > z1)
            && roads.is_road(x, z)
    };
    let perimeter = (z0 - 1..=z1 + 1)
        .flat_map(|z| (x0 - 1..=x1 + 1).map(move |x| (x, z)))
        .filter(|&tile| ring(tile));
    if paved(kind) {
        for tile in perimeter {
            let entry = finishes.entry(tile).or_default();
            *entry = (*entry).max(Finish::Court);
        }
        return;
    }

    // Rural lots keep just a narrow lane from the arrival to the front.
    // If the facade is blocked, use the closest reachable point instead.
    let front = (site.x.round() as i32, z0 - 1);
    let distance = |(x, z): Tile| x.abs_diff(front.0) + z.abs_diff(front.1);
    let Some(start) = arrival
        .filter(|&t| ring(t))
        .or_else(|| perimeter.min_by_key(|&t| distance(t)))
    else {
        return;
    };
    let mut open = VecDeque::from([start]);
    let mut parent = BTreeMap::from([(start, start)]);
    let mut gate = start;
    while let Some((x, z)) = open.pop_front() {
        let d = distance((x, z));
        if d < distance(gate) {
            gate = (x, z);
        }
        if d == 0 {
            break;
        }
        for (a, b) in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
            let t = (a, b);
            if ring(t) && !parent.contains_key(&t) && roads.joined(a.min(x), b.min(z), a != x) {
                parent.insert(t, (x, z));
                open.push_back(t);
            }
        }
    }
    let mut tile = gate;
    loop {
        finishes.entry(tile).or_insert(Finish::Lane);
        if tile == start {
            break;
        }
        tile = parent[&tile];
    }
}

#[cfg(test)]
mod tests;
