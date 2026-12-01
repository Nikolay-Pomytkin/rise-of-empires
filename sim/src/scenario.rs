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
    /// Stone deposits near the start.
    pub stone: Vec<EntityId>,
}

/// A forest's trees around its centre, in tiles. Written out (rather than
/// computed with trig) so every platform places them identically.
const FOREST: [(f32, f32); 12] = [
    (0.0, 0.0),
    (1.4, 0.3),
    (-0.9, 1.2),
    (0.2, -1.5),
    (-1.6, -0.4),
    (1.1, 1.6),
    (2.2, -1.0),
    (-0.4, 2.3),
    (-2.3, 1.0),
    (0.9, -2.6),
    (-1.9, -1.9),
    (2.6, 1.2),
];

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
/// forest and two stone deposits inside the starting borders. Players must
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

    let forest = spawn_forest(world, map, (sx - 9.0, sz - 8.0), FOREST.len());
    // Inside the city border, so a smelter there helps their mines.
    let stone = [(sx + 7.0, sz + 5.0), (sx - 8.0, sz + 3.0)]
        .into_iter()
        .filter(|&(x, z)| map.is_land(x, z))
        .map(|(x, z)| spawn_resource(world, ResourceType::Stone, x, z))
        .collect();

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
) -> Vec<EntityId> {
    FOREST
        .iter()
        .take(trees)
        .map(|&(dx, dz)| (cx + dx, cz + dz))
        .filter(|&(x, z)| map.is_land(x, z))
        .map(|(x, z)| spawn_resource(world, ResourceType::Wood, x, z))
        .collect()
}

/// Forests and stone deposits across the continents, away from the starts.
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
            let size = 6 + (rng.next() % 7) as usize;
            let (cx, cz) = ((x + jx) as f32, (z + jz) as f32);
            x += SCATTER_STEP;

            let clear = starts
                .iter()
                .all(|&(sx, sz)| shared::distance(cx, cz, sx, sz) > START_CLEARING);
            // Keep a margin of land around each feature.
            let dry = [(0.0, 0.0), (3.0, 0.0), (-3.0, 0.0), (0.0, 3.0), (0.0, -3.0)]
                .iter()
                .all(|&(dx, dz)| map.is_land(cx + dx, cz + dz));
            if !clear || !dry {
                continue;
            }
            if roll < 55 {
                spawn_forest(world, map, (cx, cz), size);
            } else if roll < 70 {
                spawn_resource(world, ResourceType::Stone, cx, cz);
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

fn spawn_resource(world: &mut World, resource_type: ResourceType, x: f32, z: f32) -> EntityId {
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
