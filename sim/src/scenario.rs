//! Authoritative starting layout shared by the client, headless runner, and tests.
//!
//! Spawning happens inside the sim world. Renderers only see the resulting snapshot.

use bevy_ecs::prelude::*;
use shared::{BuildingType, EntityId, GameMap, PlayerId, ResourceType, UnitType};

use crate::components::*;
use crate::data::GameData;
use crate::systems::{spawn_building, spawn_unit};
use crate::world::{EntityIdGenerator, SimWorld, WorldMap};
use crate::TickConfig;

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
const PEAK_SPACING: f32 = 1.9;

/// Where the `count` trees of a forest stand around its centre: points of a
/// jittered grid, the nearest to the centre first, so a forest of any size
/// is a rough disc.
fn forest_offsets(rng: &mut SplitMix, count: usize) -> Vec<(f32, f32)> {
    cluster_offsets(rng, count, TREE_SPACING, 0.35, 0.4)
}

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
/// more forests and deposits over the continents.
///
/// Every base is the same: a finished town center, three citizens, and a
/// forest and a mountain inside the starting borders. Players must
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

    let mut citizens = Vec::with_capacity(3);
    for i in 0..3 {
        citizens.push(spawn_citizen(
            world,
            player,
            sx - 3.0 + i as f32 * 2.0,
            sz + 4.0,
        ));
    }

    let mut rng = SplitMix(map.digest() ^ (u64::from(player.0) << 40) ^ 0xba5e);
    // Both well inside the borders, so they start out explored, and close
    // enough that a camp or mine beside them stands inside the city (where a
    // granary-style building helps it).
    let forest = spawn_forest(world, map, (sx - 8.0, sz - 7.0), START_FOREST, &mut rng);
    let stone = spawn_mountain(world, map, (sx + 7.0, sz + 7.0), START_MOUNTAIN, &mut rng);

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
    forest_offsets(rng, trees)
        .into_iter()
        .map(|(dx, dz)| (cx + dx, cz + dz))
        .filter(|&(x, z)| map.is_land(x, z))
        .map(|(x, z)| spawn_resource(world, ResourceType::Wood, x, z))
        .collect()
}

/// A mountain: `peaks` stone nodes, each two tiles across, in a cluster.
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
            [(-0.9, -0.9), (0.9, -0.9), (0.9, 0.9), (-0.9, 0.9)]
                .iter()
                .all(|(dx, dz)| map.is_land(x + dx, z + dz))
        })
        .map(|(x, z)| spawn_resource(world, ResourceType::Stone, x, z))
        .collect()
}

/// Forests of 4 to 16 trees and mountains of 3 to 9 peaks across the land,
/// away from the starts.
/// Positions come from a hash of the map, so every run of a seed agrees.
fn scatter_wilds(world: &mut World, map: &GameMap) {
    let mut rng = SplitMix(map.digest() ^ 0x5eed_f0e5_7000);
    let half = map.half();
    let starts = map.starts().to_vec();
    let mut z = -half + SCATTER_STEP / 2;
    while z < half {
        let mut x = -half + SCATTER_STEP / 2;
        while x < half {
            let jx = (rng.next() % 13) as i32 - 6;
            let jz = (rng.next() % 13) as i32 - 6;
            let roll = rng.next() % 100;
            let trees = 4 + (rng.next() % 13) as usize;
            let peaks = 3 + (rng.next() % 7) as usize;
            let (cx, cz) = ((x + jx) as f32, (z + jz) as f32);
            x += SCATTER_STEP;

            let clear = starts
                .iter()
                .all(|&(sx, sz)| shared::distance(cx, cz, sx, sz) > START_CLEARING);
            // Keep a margin of land around each feature.
            let dry = [(0.0, 0.0), (5.0, 0.0), (-5.0, 0.0), (0.0, 5.0), (0.0, -5.0)]
                .iter()
                .all(|&(dx, dz)| map.is_land(cx + dx, cz + dz));
            if !clear || !dry {
                continue;
            }
            if roll < 55 {
                spawn_forest(world, map, (cx, cz), trees, &mut rng);
            } else if roll < 70 {
                spawn_mountain(world, map, (cx, cz), peaks, &mut rng);
            }
        }
        z += SCATTER_STEP;
    }
}

/// SplitMix64: small, fast, and identical everywhere.
struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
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

pub(crate) fn spawn_resource(
    world: &mut World,
    resource_type: ResourceType,
    x: f32,
    z: f32,
) -> EntityId {
    let sim_id = world.resource_mut::<EntityIdGenerator>().next();
    let entity = world
        .spawn((
            SimEntity::new(sim_id),
            SimPosition::new(x, z),
            Owner::neutral(),
            ResourceNode::new(resource_type),
        ))
        .id();
    world
        .resource_mut::<SimWorld>()
        .register_entity(sim_id, entity);
    sim_id
}
