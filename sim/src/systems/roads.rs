//! Roads round every finished building, from each one to its town center,
//! and along every trade road a caravan has opened (see `shared::roads`).
//!
//! Units walk faster on them ([`ROAD_SPEED_PERCENT`], in `movement`) and
//! plan their paths along them (in `pathfinding`). Roads never block
//! anything: a building laid over one moves the road.

use bevy_ecs::prelude::*;
use shared::{BuildingType, RoadFingerprint, RoadInputs, RoadNetwork, RoadNodes, RoadSite};

use crate::components::*;
use crate::systems::pathfinding::RoadReach;
use crate::systems::TerritoryMap;
use crate::world::{MapNodes, SimWorld, WorldMap};

/// How fast a land unit walks on a road, in percent of its usual speed.
pub const ROAD_SPEED_PERCENT: u32 = 150;

/// Every road on the map, worked out again whenever the buildings, the
/// trees and peaks, or the borders change.
#[derive(Resource, Default)]
pub struct Roads {
    network: RoadNetwork,
    /// Where they are, coarsely, for path estimates.
    reach: RoadReach,
    /// What they were worked out from.
    print: RoadFingerprint,
    /// The trees and peaks, and their part of any fingerprint: they never
    /// change in a match, so it is worked out once.
    nodes: (RoadNodes, RoadFingerprint),
}

impl Roads {
    pub fn new(network: RoadNetwork) -> Self {
        Self {
            reach: RoadReach::new(&network),
            network,
            ..Self::default()
        }
    }

    pub fn network(&self) -> &RoadNetwork {
        &self.network
    }

    /// Whether the tile under grid position (x, z) is road.
    pub fn at(&self, x: f32, z: f32) -> bool {
        self.network.road_at(x, z)
    }

    pub(crate) fn reach(&self) -> &RoadReach {
        &self.reach
    }
}

/// The share of its usual speed a unit has at (x, z) on `roads`, as a
/// factor: [`ROAD_SPEED_PERCENT`] on a road, 1 elsewhere.
pub fn road_speed_factor(roads: &Roads, x: f32, z: f32) -> f32 {
    if roads.at(x, z) {
        ROAD_SPEED_PERCENT as f32 / 100.0
    } else {
        1.0
    }
}

type SiteQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static SimPosition,
        &'static Building,
        Option<&'static Owner>,
        Has<UnderConstruction>,
    ),
>;

/// Every building, as roads see it.
fn sites<'a>(buildings: &'a SiteQuery) -> impl Iterator<Item = RoadSite> + 'a {
    buildings
        .iter()
        .map(|(entity, pos, building, owner, site)| RoadSite {
            id: entity.id.0,
            owner: owner.map(|o| o.player_id),
            town_center: building.building_type == BuildingType::TownCenter,
            x: pos.x,
            z: pos.z,
            footprint: building.footprint,
            finished: !site,
            barrier: shared::Barrier::of(building.building_type),
        })
}

/// Every trade road the players' caravans have opened, as building ids.
fn trade_roads(sim_world: &SimWorld) -> impl Iterator<Item = (u64, u64)> + '_ {
    sim_world
        .players
        .values()
        .flat_map(|state| state.trade_roads.iter().map(|(a, b)| (a.0, b.0)))
}

/// Lay out the roads again when what they depend on has changed: the
/// buildings, the trees and peaks, the borders, or the trade roads. Runs right after the
/// borders, so this tick's roads come from the world as the last tick left
/// it, the same world the last snapshot showed.
pub fn road_system(
    mut roads: ResMut<Roads>,
    map: Res<WorldMap>,
    territory: Res<TerritoryMap>,
    sim_world: Res<SimWorld>,
    buildings: SiteQuery,
    nodes: Res<MapNodes>,
) {
    if nodes.is_changed() {
        let nodes = nodes.all().iter().map(|node| {
            let [x, _, z] = node.position;
            (node.resource, x, z)
        });
        let mut print = RoadFingerprint::default();
        for (resource, x, z) in nodes.clone() {
            print.node(resource, x, z);
        }
        roads.nodes = (RoadNodes::new(nodes), print);
    }
    let mut print = RoadFingerprint::new(&map.0, &territory.0);
    print.add_all(&roads.nodes.1);
    for site in sites(&buildings) {
        print.site(&site);
    }
    for (a, b) in trade_roads(&sim_world) {
        print.trade_road(a, b);
    }
    if print == roads.print {
        return;
    }
    let inputs = RoadInputs::among(roads.nodes.0.clone(), sites(&buildings))
        .with_trade_roads(trade_roads(&sim_world));
    let network =
        RoadNetwork::compute_after(&roads.network, &map.0, &territory.0, inputs, |_, _| {});
    roads.reach = RoadReach::new(&network);
    roads.network = network;
    roads.print = print;
}
