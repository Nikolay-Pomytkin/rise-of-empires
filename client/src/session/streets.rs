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
    /// The quieter parts of a building's perimeter still carry the speed bonus.
    #[default]
    Yard,
    Lane,
    Court,
    Street,
}

pub(super) fn paved(kind: BuildingType) -> bool {
    use BuildingType::*;
    !matches!(kind, Farm | LumberCamp | Mine | OilWell | Wall | Gate)
}

pub(super) fn layout(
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
    let roads = RoadNetwork::compute_with_routes(map, territory, inputs, |id, tile| {
        // The planner walks back from the destination. A different route
        // skimming this lot must not steal the path to the front door.
        if let Some(id) = id {
            arrivals.entry(id).or_insert(tile);
        }
        // Intercity caravan routes and access to extraction sites stay rural.
        let finish = if id.is_some_and(|id| paved(kinds[&id])) {
            Finish::Street
        } else {
            Finish::Lane
        };
        let entry = finishes.entry(tile).or_default();
        *entry = (*entry).max(finish);
    });
    for site in sites {
        frontage(
            &roads,
            &mut finishes,
            site,
            kinds[&site.id],
            arrivals.get(&site.id).copied(),
        );
    }
    (roads, finishes)
}

/// The route search stops anywhere on the perimeter, often at a back
/// corner. Follow the joined, walkable perimeter to a front door. Leave
/// the rest of the ring as worn ground instead of paving the entire lot.
fn frontage(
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
    // Most buildings face the camera along -Z. A blocked facade can
    // instead open to the nearest accessible side.
    let front = (site.x.round() as i32, z0 - 1);
    let perimeter = (z0 - 1..=z1 + 1)
        .flat_map(|z| (x0 - 1..=x1 + 1).map(move |x| (x, z)))
        .filter(|&tile| ring(tile));
    let distance = |(x, z): Tile| x.abs_diff(front.0) + z.abs_diff(front.1);
    let Some(nearest) = perimeter.clone().min_by_key(|&t| distance(t)) else {
        return;
    };
    // Link all incoming streets to the city's square. The other lots
    // have just one destination, or a doorstep when they stand alone.
    let mut starts: Vec<_> = if site.town_center {
        perimeter
            .filter(|t| finishes.get(t) == Some(&Finish::Street))
            .collect()
    } else {
        arrival.into_iter().filter(|&t| ring(t)).collect()
    };
    if starts.is_empty() {
        starts.push(nearest);
    }
    for start in starts {
        let mut open = VecDeque::from([start]);
        let mut parent = BTreeMap::from([(start, start)]);
        // Find the closest reachable door along this ring only. Never jump
        // across a neighbouring ring or over a tree, wall or shoreline.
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

        let access = if paved(kind) {
            Finish::Court
        } else {
            Finish::Lane
        };
        let mut tile = gate;
        loop {
            let entry = finishes.entry(tile).or_default();
            *entry = (*entry).max(access);
            match parent.get(&tile) {
                Some(&prev) if prev != tile => tile = prev,
                _ => break,
            }
        }
        if paved(kind) {
            for dx in [-1, 1] {
                let next = (gate.0 + dx, gate.1);
                if ring(next) && roads.joined(next.0.min(gate.0), gate.1, true) {
                    let tile = finishes.entry(next).or_default();
                    *tile = (*tile).max(Finish::Court);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
