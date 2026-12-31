//! Authoritative starting layout shared by the client, headless runner, and tests.
//!
//! Spawning happens inside the sim world. Renderers only see the resulting snapshot.

use bevy_ecs::prelude::*;
use shared::{BuildingType, EntityId, GameMap, PlayerId, ResourceType, UnitType};

use crate::components::*;
use crate::data::GameData;
use crate::rng::SplitMix;
use crate::systems::{spawn_building, spawn_unit};
use crate::world::{EntityIdGenerator, SimWorld, WorldMap};
use crate::TickConfig;

mod groves;
mod ruins;
pub(crate) use ruins::place_ruins;
mod shares;
mod starts;
use groves::forest_offsets;

/// One player's starting base: the entity ids created for it.
#[derive(Clone, Debug)]
pub struct SkirmishLayout {
    pub player: PlayerId,
    /// The player's start position (grid x, z): the town center's tile.
    pub start: (f32, f32),
    pub town_center: EntityId,
    pub citizens: Vec<EntityId>,
    /// Trees of the forest near the start.
    pub forest: Vec<EntityId>,
    /// The peaks of the mountain near the start.
    pub stone: Vec<EntityId>,
}

/// Trees in the forest by each start: room for a lumber camp's full crew.
const START_FOREST: usize = 12;
/// Peaks in the mountain by each start.
const START_MOUNTAIN: usize = 6;
/// Tree spacing in a forest, and peak spacing in a mountain, in tiles.
const TREE_SPACING: f32 = 1.4;
const PEAK_SPACING: f32 = 2.85;

/// Where the `count` peaks of a mountain stand around its centre: a tighter,
/// lumpier cluster than a forest, so it reads as one range.
fn mountain_offsets(rng: &mut SplitMix, count: usize) -> Vec<(f32, f32)> {
    cluster_offsets(rng, count, PEAK_SPACING, 0.3, 1.3)
}

/// `count` points of a grid `spacing` apart, each nudged up to `jitter`
/// either way, taken nearest the centre first. `lumps` adds up to that much
/// (in grid steps) to each point's distance before sorting, so the cluster's
/// outline is irregular.
fn cluster_offsets(
    rng: &mut SplitMix,
    count: usize,
    spacing: f32,
    jitter: f32,
    lumps: f32,
) -> Vec<(f32, f32)> {
    let mut unit = || (rng.next() % 1001) as f32 / 1000.0;
    let reach = 5;
    let mut points: Vec<(f32, f32, f32)> = Vec::new();
    for j in -reach..=reach {
        for i in -reach..=reach {
            let x = i as f32 * spacing + (unit() * 2.0 - 1.0) * jitter;
            let z = j as f32 * spacing + (unit() * 2.0 - 1.0) * jitter;
            let rank = ((i * i + j * j) as f32).sqrt() + unit() * lumps;
            points.push((rank, x, z));
        }
    }
    // Ties keep grid order, so the result is the same everywhere.
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points
        .into_iter()
        .take(count)
        .map(|(_, x, z)| (x, z))
        .collect()
}

/// Spacing of the grid that wild forests and deposits are scattered on.
const SCATTER_STEP: i32 = 24;
/// Trees in a forest in the wild, and peaks in a range, from the fewest to
/// the most.
pub const WILD_TREES: (u64, u64) = (4, 16);
pub const WILD_PEAKS: (u64, u64) = (3, 9);
/// No wild resources this close to a start: each start has its own.
const START_CLEARING: f32 = 22.0;

/// Spawn the standard skirmish: a base for player 1 at the map's first
/// start, and forests and stone deposits scattered over the continents.
///
/// Players must already exist on [`SimWorld`]. The map keeps dry land around
/// every start, so the whole layout lands on the same continent.
pub fn spawn_skirmish(world: &mut World) -> SkirmishLayout {
    spawn_bases(world, &[PlayerId::PLAYER_1])
        .pop()
        .expect("one base per player")
}

/// Spawn a base for each of `players`, in order: the first at the map's
/// first start position, the second at its second, and so on. Then scatter
/// more forests and deposits over the continents, and fish sites over the
/// water (spawned last, so everything else keeps its ids).
///
/// Every base is the same: a finished town center, three citizens, and a
/// nearby forest and a mountain along the city limit. Players must
/// already exist on [`SimWorld`], and the map should have a start for each
/// of them ([`shared::GameMap::generate_for_players`]).
pub fn spawn_bases(world: &mut World, players: &[PlayerId]) -> Vec<SkirmishLayout> {
    let map = world.resource::<WorldMap>().0.clone();
    let bases = players
        .iter()
        .enumerate()
        .map(|(seat, player)| {
            let start = map.starts().get(seat).copied().unwrap_or((0.0, 0.0));
            spawn_base(world, &map, *player, start)
        })
        .collect();
    scatter_wilds(world, &map);
    if map.has_fair_starts() {
        shares::even_out(world, &map, ResourceType::Wood);
        shares::even_out(world, &map, ResourceType::Stone);
    }
    scatter_fish(world, &map);
    if map.has_fair_starts() {
        shares::even_out(world, &map, ResourceType::Food);
    }
    // Last of all, so everything before keeps its ids.
    scatter_oil(world, &map);
    scatter_rares(world, &map);
    bases
}

fn spawn_base(
    world: &mut World,
    map: &GameMap,
    player: PlayerId,
    start: (f32, f32),
) -> SkirmishLayout {
    let (sx, sz) = start;
    let town_center = spawn_town_center(world, player, sx, sz);
    // The town center a player starts with is their capital.
    if let Some(state) = world
        .resource_mut::<crate::world::SimWorld>()
        .get_player_mut(player)
    {
        state.capital = Some(town_center);
    }

    let mut citizens = Vec::with_capacity(3);
    for i in 0..3 {
        citizens.push(spawn_citizen(
            world,
            player,
            sx - 3.0 + i as f32 * 2.0,
            sz + 4.0,
        ));
    }

    let mut rng = SplitMix(map.terrain_digest() ^ (u64::from(player.0) << 40) ^ 0xba5e);
    let (forest, stone) = starts::resources(world, map, start, &mut rng);

    SkirmishLayout {
        player,
        start,
        town_center,
        citizens,
        forest,
        stone,
    }
}

fn spawn_forest(
    world: &mut World,
    map: &GameMap,
    (cx, cz): (f32, f32),
    trees: usize,
    rng: &mut SplitMix,
) -> Vec<EntityId> {
    // The tutorial uses the original Open map and its fixed landmarks.
    let offsets = if map.kind() == shared::MapKind::Open {
        cluster_offsets(rng, trees, TREE_SPACING, 0.35, 0.4)
    } else {
        forest_offsets(rng, trees)
    };
    offsets
        .into_iter()
        .map(|(dx, dz)| (cx + dx, cz + dz))
        .filter(|&(x, z)| map.is_land(x, z))
        .map(|(x, z)| spawn_resource(world, ResourceType::Wood, x, z))
        .collect()
}

/// A mountain: `peaks` stone nodes, each three tiles across, in a cluster.
fn spawn_mountain(
    world: &mut World,
    map: &GameMap,
    (cx, cz): (f32, f32),
    peaks: usize,
    rng: &mut SplitMix,
) -> Vec<EntityId> {
    mountain_offsets(rng, peaks)
        .into_iter()
        .map(|(dx, dz)| (cx + dx, cz + dz))
        // The whole peak on land.
        .filter(|&(x, z)| {
            [(-1.4, -1.4), (1.4, -1.4), (1.4, 1.4), (-1.4, 1.4)]
                .iter()
                .all(|(dx, dz)| map.is_land(x + dx, z + dz))
        })
        .map(|(x, z)| spawn_resource(world, ResourceType::Stone, x, z))
        .collect()
}

/// A forest of `count` trees or a mountain of `count` peaks round
/// `centre`, laid out as the map's own are, or a single other node there:
/// for tests that need one in a particular place.
#[cfg(test)]
pub(crate) fn spawn_cluster(
    world: &mut World,
    resource: ResourceType,
    centre: (f32, f32),
    count: usize,
    seed: u64,
) -> Vec<EntityId> {
    let map = world.resource::<WorldMap>().0.clone();
    let mut rng = SplitMix(seed);
    match resource {
        ResourceType::Wood => spawn_forest(world, &map, centre, count, &mut rng),
        ResourceType::Stone => spawn_mountain(world, &map, centre, count, &mut rng),
        _ => vec![spawn_resource(world, resource, centre.0, centre.1)],
    }
}

/// A number from the least to the most, each as likely.
fn one_in(rng: &mut SplitMix, (least, most): (u64, u64)) -> usize {
    (least + rng.next() % (most - least + 1)) as usize
}

/// Forests ([`WILD_TREES`]) and mountains ([`WILD_PEAKS`]) across the land,
/// away from the starts.
/// Positions come from a hash of the map's terrain (not its biomes), so
/// every run of a seed agrees.
fn scatter_wilds(world: &mut World, map: &GameMap) {
    let mut rng = SplitMix(map.terrain_digest() ^ 0x5eed_f0e5_7000);
    let half = map.half();
    let starts = map.starts().to_vec();
    let starting_peaks: Vec<_> = world
        .resource::<crate::world::MapNodes>()
        .all()
        .iter()
        .filter(|n| n.resource == ResourceType::Stone)
        .map(|n| (n.position[0], n.position[2]))
        .collect();
    let mut z = -half + SCATTER_STEP / 2;
    while z < half {
        let mut x = -half + SCATTER_STEP / 2;
        while x < half {
            let jx = (rng.next() % 13) as i32 - 6;
            let jz = (rng.next() % 13) as i32 - 6;
            let roll = rng.next() % 100;
            let trees = one_in(&mut rng, WILD_TREES);
            let peaks = one_in(&mut rng, WILD_PEAKS);
            let (cx, cz) = ((x + jx) as f32, (z + jz) as f32);
            x += SCATTER_STEP;

            let clear = starts
                .iter()
                .all(|&(sx, sz)| shared::distance(cx, cz, sx, sz) > START_CLEARING);
            // Keep a margin of land around each feature.
            let dry = [(0.0, 0.0), (5.0, 0.0), (-5.0, 0.0), (0.0, 5.0), (0.0, -5.0)]
                .iter()
                .all(|&(dx, dz)| map.is_land(cx + dx, cz + dz));
            if !clear || !dry || roll >= 70 {
                continue;
            }
            let mountain = roll >= 55;
            // Leave five tiles for a wild stand and five for the miners.
            // Also keep unrelated peaks outside the initial border.
            let near_mine = starting_peaks
                .iter()
                .any(|&(x, z)| shared::distance(cx, cz, x, z) < 10.);
            let near_capital = mountain
                && starts
                    .iter()
                    .any(|&(x, z)| shared::distance(cx, cz, x, z) < shared::BORDER_RADIUS + 6.);
            if map.kind() != shared::MapKind::Open && (near_mine || near_capital) {
                // Consume the same draws so distant stands don't move.
                if mountain {
                    mountain_offsets(&mut rng, peaks);
                } else {
                    forest_offsets(&mut rng, trees);
                }
            } else if mountain {
                spawn_mountain(world, map, (cx, cz), peaks, &mut rng);
            } else {
                spawn_forest(world, map, (cx, cz), trees, &mut rng);
            }
        }
        z += SCATTER_STEP;
    }
}

/// Fish sites off each start's nearest shores.
const START_FISH: usize = 4;
/// Spacing of the grid fish sites are scattered on, in tiles.
const FISH_STEP: i32 = 14;
/// Fish sites keep at least this far apart, in tiles.
const FISH_SPACING: f32 = 2.5;

/// The eight compass directions as whole-tile steps.
const STEPS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Whether (x, z) is open water: water, and water a tile and two tiles
/// around it, so a fish site never hugs the shore.
fn open_water(map: &GameMap, x: f32, z: f32) -> bool {
    map.on_map(x, z)
        && !map.is_land(x, z)
        && [1.0, 2.0].iter().all(|&r| {
            STEPS.iter().all(|&(dx, dz)| {
                let (px, pz) = (x + dx as f32 * r, z + dz as f32 * r);
                map.on_map(px, pz) && !map.is_land(px, pz)
            })
        })
}

/// Fish sites (food nodes in the water) scattered over coastal waters, more
/// thinly out at sea, and a few off every start's nearest shore so each
/// player has some within reach of a first dockyard.
fn scatter_fish(world: &mut World, map: &GameMap) {
    let mut rng = SplitMix(map.terrain_digest() ^ 0xf154_5175_0000);
    let mut placed: Vec<(f32, f32)> = Vec::new();
    let place = |world: &mut World, placed: &mut Vec<(f32, f32)>, x: f32, z: f32| {
        let (x, z) = (x.round(), z.round());
        if !open_water(map, x, z)
            || placed
                .iter()
                .any(|&(px, pz)| shared::distance(x, z, px, pz) < FISH_SPACING)
        {
            return false;
        }
        placed.push((x, z));
        spawn_resource(world, ResourceType::Food, x, z);
        true
    };

    // Off each start: walk out in every direction to the shore, and fish
    // off the nearest shores first.
    for &(sx, sz) in map.starts() {
        let mut shores: Vec<(i32, (i32, i32))> = STEPS
            .iter()
            .filter_map(|&(dx, dz)| {
                (1..40)
                    .find(|&r| !map.is_land(sx + (dx * r) as f32, sz + (dz * r) as f32))
                    .map(|r| (r * if dx != 0 && dz != 0 { 14 } else { 10 }, (dx, dz)))
            })
            .collect();
        shores.sort();
        let mut count = 0;
        'shores: for (_, (dx, dz)) in shores {
            let shore = (1..40)
                .find(|&r| !map.is_land(sx + (dx * r) as f32, sz + (dz * r) as f32))
                .unwrap_or(1);
            for out in [3, 5, 7] {
                for side in [0, 2, -2] {
                    let r = (shore + out) as f32;
                    // Sideways: the perpendicular step.
                    let (px, pz) = (-dz as f32 * side as f32, dx as f32 * side as f32);
                    let (x, z) = (sx + dx as f32 * r + px, sz + dz as f32 * r + pz);
                    if place(world, &mut placed, x, z) {
                        count += 1;
                        if count >= START_FISH {
                            break 'shores;
                        }
                    }
                }
            }
        }
    }

    // Everywhere else: often near a coast, now and then far out.
    let half = map.half();
    let mut z = -half + FISH_STEP / 2;
    while z < half {
        let mut x = -half + FISH_STEP / 2;
        while x < half {
            let jx = (rng.next() % 9) as i32 - 4;
            let jz = (rng.next() % 9) as i32 - 4;
            let roll = rng.next() % 100;
            let (cx, cz) = ((x + jx) as f32, (z + jz) as f32);
            x += FISH_STEP;
            let coastal = STEPS.iter().any(|&(dx, dz)| {
                (3..12).any(|r| map.is_land(cx + (dx * r) as f32, cz + (dz * r) as f32))
            });
            let chance = if coastal { 45 } else { 6 };
            if roll >= chance {
                continue;
            }
            // A small school: one to three sites.
            let size = 1 + (rng.next() % 3) as i32;
            for i in 0..size {
                let (ox, oz) = STEPS[((rng.next() % 8) as usize + i as usize) % 8];
                place(
                    world,
                    &mut placed,
                    cx + (ox * 3 * i) as f32,
                    cz + (oz * 3 * i) as f32,
                );
            }
        }
        z += FISH_STEP;
    }
}

fn spawn_town_center(world: &mut World, player_id: PlayerId, x: f32, z: f32) -> EntityId {
    let def = world
        .resource::<GameData>()
        .building_defs
        .for_type(BuildingType::TownCenter)
        .cloned()
        .expect("validated game data defines every building type");
    let tick_rate = world.resource::<TickConfig>().tick_rate;
    let sim_id = world.resource_scope(|world, mut sim_world: Mut<SimWorld>| {
        world.resource_scope(|world, mut id_gen: Mut<EntityIdGenerator>| {
            spawn_building(
                &mut world.commands(),
                &mut sim_world,
                &mut id_gen,
                &def,
                tick_rate,
                player_id,
                (x, z),
                true,
            )
        })
    });
    world.flush();
    sim_id
}

fn spawn_citizen(world: &mut World, player_id: PlayerId, x: f32, z: f32) -> EntityId {
    let def = world
        .resource::<GameData>()
        .unit_defs
        .for_type(UnitType::Citizen)
        .cloned()
        .expect("validated game data defines every unit type");

    let sim_id = world.resource_scope(|world, mut sim_world: Mut<SimWorld>| {
        world.resource_scope(|world, mut id_gen: Mut<EntityIdGenerator>| {
            spawn_unit(
                &mut world.commands(),
                &mut sim_world,
                &mut id_gen,
                &def,
                player_id,
                x,
                z,
            )
        })
    });
    world.flush();
    sim_id
}

/// Oil seeps within each start's borders but outside its city, a tile or
/// two apart.
const START_OIL: usize = 2;
/// How far from a start its seeps lie, in tiles, and with fair starts how far
/// else, where there is no room that far in any direction.
const START_OIL_REACH: [i32; 3] = [17, 19, 15];
/// Spacing of the grid oil is scattered on, in tiles.
const OIL_STEP: i32 = 30;
/// A seep keeps this far from any other resource node, in tiles.
const OIL_CLEARANCE: f32 = 4.0;

/// The directions from a start and how far out to look along each for what
/// lies beside it: all eight from the `first` on at the first of `reaches`,
/// then, so that nobody goes without where starts are fair, at the others.
fn round_a_start(
    map: &GameMap,
    first: usize,
    reaches: [i32; 3],
) -> impl Iterator<Item = ((i32, i32), f32)> {
    let far = if map.has_fair_starts() { 3 } else { 1 };
    let reaches = reaches.into_iter().take(far);
    reaches.flat_map(move |reach| {
        (0..8).map(move |turn| {
            let (dx, dz) = STEPS[(first + turn) % 8];
            let scale = if dx != 0 && dz != 0 { 0.71 } else { 1.0 };
            ((dx, dz), reach as f32 * scale)
        })
    })
}

/// Oil seeps: a pair a little way out from every start (beyond its city,
/// inside its borders), and more scattered over open land, away from the
/// starts. Seeded from the terrain, like the forests.
fn scatter_oil(world: &mut World, map: &GameMap) {
    let mut taken: Vec<(f32, f32)> = {
        let mut nodes = world.query::<(&SimPosition, &crate::components::ResourceNode)>();
        nodes.iter(world).map(|(pos, _)| (pos.x, pos.z)).collect()
    };
    let mut rng = SplitMix(map.terrain_digest() ^ 0x0011_5eef_0000);
    // Land under the whole seep and a tile round it, clear of other nodes.
    let open = |taken: &[(f32, f32)], x: f32, z: f32| {
        [-2.0, 0.0, 2.0].iter().all(|&dx| {
            [-2.0, 0.0, 2.0]
                .iter()
                .all(|&dz| map.on_map(x + dx, z + dz) && map.is_land(x + dx, z + dz))
        }) && taken
            .iter()
            .all(|&(tx, tz)| shared::distance(x, z, tx, tz) >= OIL_CLEARANCE)
    };
    let place = |world: &mut World, taken: &mut Vec<(f32, f32)>, x: f32, z: f32| {
        let (x, z) = (x.round(), z.round());
        if !open(taken, x, z) {
            return false;
        }
        taken.push((x, z));
        spawn_resource(world, ResourceType::Oil, x, z);
        true
    };

    // Near each start: the pair along the first direction (from a seeded
    // start) with room for both.
    for &(sx, sz) in map.starts() {
        let first = (rng.next() % 8) as usize;
        for ((dx, dz), r) in round_a_start(map, first, START_OIL_REACH) {
            let (cx, cz) = (sx + dx as f32 * r, sz + dz as f32 * r);
            // Two seeps side by side, across the direction.
            let (px, pz) = (-dz as f32 * 2.0, dx as f32 * 2.0);
            let spots = [(cx - px, cz - pz), (cx + px, cz + pz)];
            if spots
                .iter()
                .all(|&(x, z)| open(&taken, x.round(), z.round()))
            {
                for (x, z) in spots.into_iter().take(START_OIL) {
                    place(world, &mut taken, x, z);
                }
                break;
            }
        }
    }

    // Elsewhere: now and then, away from the starts.
    let half = map.half();
    let starts = map.starts().to_vec();
    let mut z = -half + OIL_STEP / 2;
    while z < half {
        let mut x = -half + OIL_STEP / 2;
        while x < half {
            let jx = (rng.next() % 15) as i32 - 7;
            let jz = (rng.next() % 15) as i32 - 7;
            let roll = rng.next() % 100;
            let (cx, cz) = ((x + jx) as f32, (z + jz) as f32);
            x += OIL_STEP;
            let clear = starts
                .iter()
                .all(|&(sx, sz)| shared::distance(cx, cz, sx, sz) > START_CLEARING);
            if clear && roll < 35 {
                place(world, &mut taken, cx, cz);
            }
        }
        z += OIL_STEP;
    }
}

/// Rare resource sites by each start: one the first age shows, and one the
/// second does, beyond its city and inside its borders. The other distances
/// are as for oil.
const START_RARE_REACH: [i32; 3] = [16, 18, 14];
/// Spacing of the grid rare resource sites are scattered on, in tiles.
const RARE_STEP: i32 = 26;
/// Out of a hundred, the chance a point of that grid has a site.
const RARE_CHANCE: u64 = 45;
/// A site keeps this far from any resource node or other site, in tiles.
const RARE_CLEARANCE: f32 = 4.5;

/// Rare resource sites (`shared::rares`): one revealed in the first age and
/// one in the second a little way out from every start, and more of every
/// rare scattered over open land, away from the starts, the rares taken in
/// a seeded order so every one turns up. Seeded from the terrain, like the
/// forests; placed after everything else, so earlier ids stay put.
fn scatter_rares(world: &mut World, map: &GameMap) {
    let mut taken: Vec<(f32, f32)> = world
        .resource::<crate::world::MapNodes>()
        .all()
        .iter()
        .map(|node| (node.position[0], node.position[2]))
        .collect();
    // The rares in the order their ages come, and the first two ages' own.
    let (first, second) = {
        let data = world.resource::<GameData>();
        let order = |rare: shared::Rare| {
            data.rares
                .get(rare)
                .and_then(|def| data.tech_tree.get_age(&def.revealed_in))
                .map_or(u32::MAX, |age| age.order)
        };
        let earliest = shared::Rare::ALL.iter().map(|&r| order(r)).min();
        let of = |age: Option<u32>| -> Vec<shared::Rare> {
            shared::Rare::ALL
                .iter()
                .copied()
                .filter(|&r| Some(order(r)) == age)
                .collect()
        };
        let next = shared::Rare::ALL
            .iter()
            .map(|&r| order(r))
            .filter(|&o| Some(o) > earliest)
            .min();
        (of(earliest), of(next))
    };
    let mut rng = SplitMix(map.terrain_digest() ^ 0x5a1e_0f_ea57_0000);
    // Land under the whole site and a tile round it, clear of other nodes.
    let open = |taken: &[(f32, f32)], x: f32, z: f32| {
        [-2.0, 0.0, 2.0].iter().all(|&dx| {
            [-2.0, 0.0, 2.0]
                .iter()
                .all(|&dz| map.on_map(x + dx, z + dz) && map.is_land(x + dx, z + dz))
        }) && taken
            .iter()
            .all(|&(tx, tz)| shared::distance(x, z, tx, tz) >= RARE_CLEARANCE)
    };

    // Near each start: one of each of the first two ages', each along the
    // first direction (from a seeded one) with room for it.
    for &(sx, sz) in map.starts() {
        for pool in [&first, &second] {
            if pool.is_empty() {
                continue;
            }
            let rare = pool[(rng.next() % pool.len() as u64) as usize];
            let start = (rng.next() % 8) as usize;
            // A city ridge can fill the last free compass bearing on a
            // narrow coast. Try the usual sites first, then step sideways
            // along the same ring without relaxing the clearance rules.
            let shifts: &[f32] = if map.geography() == shared::Geography::CityMines
                && map.kind() != shared::MapKind::Open
            {
                &[0., 4., -4., 2., -2., 6., -6.]
            } else {
                &[0.]
            };
            let sites = shifts.iter().flat_map(|&shift| {
                round_a_start(map, start, START_RARE_REACH).map(move |((dx, dz), r)| {
                    let (dx, dz) = (dx as f32, dz as f32);
                    (
                        (sx + dx * r - dz * shift).round(),
                        (sz + dz * r + dx * shift).round(),
                    )
                })
            });
            for (x, z) in sites {
                if open(&taken, x, z) {
                    taken.push((x, z));
                    spawn_rare(world, rare, x, z);
                    break;
                }
            }
        }
    }

    // Elsewhere: every rare in turn, in a seeded order.
    let mut order: Vec<shared::Rare> = shared::Rare::ALL.to_vec();
    for i in (1..order.len()).rev() {
        order.swap(i, (rng.next() % (i as u64 + 1)) as usize);
    }
    let mut next = 0;
    let half = map.half();
    let starts = map.starts().to_vec();
    let mut z = -half + RARE_STEP / 2;
    while z < half {
        let mut x = -half + RARE_STEP / 2;
        while x < half {
            let jx = (rng.next() % 13) as i32 - 6;
            let jz = (rng.next() % 13) as i32 - 6;
            let roll = rng.next() % 100;
            let (cx, cz) = ((x + jx) as f32, (z + jz) as f32);
            x += RARE_STEP;
            let clear = starts
                .iter()
                .all(|&(sx, sz)| shared::distance(cx, cz, sx, sz) > START_CLEARING);
            if clear && roll < RARE_CHANCE && open(&taken, cx, cz) {
                taken.push((cx, cz));
                spawn_rare(world, order[next % order.len()], cx, cz);
                next += 1;
            }
        }
        z += RARE_STEP;
    }
}

fn spawn_rare(world: &mut World, rare: shared::Rare, x: f32, z: f32) -> EntityId {
    let sim_id = world.resource_mut::<EntityIdGenerator>().next();
    let position = SimPosition::new(x, z);
    let entity = world
        .spawn((
            SimEntity::new(sim_id),
            position,
            Owner::neutral(),
            RareSite(rare),
        ))
        .id();
    world
        .resource_mut::<SimWorld>()
        .register_entity(sim_id, entity);
    world
        .get_resource_or_init::<crate::world::MapRares>()
        .add(shared::MapRare {
            id: sim_id,
            rare,
            position: position.to_array(),
        });
    sim_id
}

pub(crate) fn spawn_resource(
    world: &mut World,
    resource_type: ResourceType,
    x: f32,
    z: f32,
) -> EntityId {
    let sim_id = world.resource_mut::<EntityIdGenerator>().next();
    let position = SimPosition::new(x, z);
    let entity = world
        .spawn((
            SimEntity::new(sim_id),
            position,
            Owner::neutral(),
            ResourceNode::new(resource_type),
        ))
        .id();
    world
        .resource_mut::<SimWorld>()
        .register_entity(sim_id, entity);
    // A node is part of the map from here on: it is never in a snapshot.
    world
        .get_resource_or_init::<crate::world::MapNodes>()
        .add(shared::MapNode {
            id: sim_id,
            resource: resource_type,
            position: position.to_array(),
        });
    sim_id
}
