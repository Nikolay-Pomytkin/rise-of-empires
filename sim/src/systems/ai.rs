//! Computer opponents.
//!
//! A computer player acts only through stamped commands, the same ones a
//! human sends, so it obeys every rule the command processor enforces and
//! cannot do anything a player could not. It reads the whole world (it has
//! no fog of war), decides on a fixed cadence, and stamps its commands for
//! the next tick.
//!
//! Decisions use no randomness: the same world always produces the same
//! commands, so a match replays from its seed, setup, and the human's input.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use shared::{
    check_site, AiDifficulty, BuildingType, EntityId, GameCommand, GameMap, Obstacle, PlayerId,
    ResourceBundle, ResourceType, StampedCommand, UnitType,
};

use crate::{
    components::*,
    data::GameData,
    world::{CommandBuffer, PlayerState, SimWorld, WorldMap},
    TickScheduler,
};

/// How one difficulty level plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiProfile {
    /// Ticks between decisions.
    pub think_interval: u64,
    /// Citizens it trains up to.
    pub citizens: u32,
    /// Soldiers it trains up to.
    pub soldiers: u32,
    /// Whether it builds another town center when it runs out of population.
    pub expands: bool,
}

impl AiProfile {
    pub fn for_difficulty(difficulty: AiDifficulty) -> Self {
        match difficulty {
            AiDifficulty::Easy => Self {
                think_interval: 100,
                citizens: 4,
                soldiers: 2,
                expands: false,
            },
            AiDifficulty::Medium => Self {
                think_interval: 40,
                citizens: 6,
                soldiers: 4,
                expands: false,
            },
            AiDifficulty::Hard => Self {
                think_interval: 10,
                citizens: 8,
                soldiers: 12,
                expands: true,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct AiController {
    difficulty: AiDifficulty,
    /// Sequence number of this player's next command.
    next_sequence: u64,
}

/// The computer-controlled players in this match.
#[derive(Resource, Default)]
pub struct AiPlayers {
    /// Ordered by player id so iteration is deterministic.
    controllers: BTreeMap<u8, AiController>,
}

impl AiPlayers {
    /// Hand `player` to the computer.
    pub fn add(&mut self, player: PlayerId, difficulty: AiDifficulty) {
        self.controllers.insert(
            player.0,
            AiController {
                difficulty,
                next_sequence: 0,
            },
        );
    }

    pub fn is_empty(&self) -> bool {
        self.controllers.is_empty()
    }

    /// The difficulty `player` plays at, if the computer controls it.
    pub fn difficulty(&self, player: PlayerId) -> Option<AiDifficulty> {
        self.controllers.get(&player.0).map(|c| c.difficulty)
    }

    /// Every computer player, in player-id order.
    pub fn players(&self) -> impl Iterator<Item = (PlayerId, AiDifficulty)> + '_ {
        self.controllers
            .iter()
            .map(|(id, controller)| (PlayerId(*id), controller.difficulty))
    }

    /// (player, difficulty, next command sequence) for the state hash.
    pub(crate) fn fingerprint(&self) -> impl Iterator<Item = (u8, u8, u64)> + '_ {
        self.controllers
            .iter()
            .map(|(id, c)| (*id, c.difficulty as u8, c.next_sequence))
    }
}

/// Resources are gathered within this distance of the first town center.
const HOME_RANGE: f32 = 30.0;
/// Citizens sent to each resource, as shares of the workforce. Food pays for
/// every unit, wood and stone for buildings, gold for soldiers.
const GATHER_WEIGHTS: [(ResourceType, u32); 4] = [
    (ResourceType::Food, 3),
    (ResourceType::Wood, 2),
    (ResourceType::Gold, 1),
    (ResourceType::Stone, 1),
];
/// Rings of tiles around the town center searched for a barracks site.
const BARRACKS_RINGS: std::ops::RangeInclusive<i32> = 7..=18;
/// Rings searched for another town center.
const EXPANSION_RINGS: std::ops::RangeInclusive<i32> = 12..=24;
/// A soldier this close to its muster post is left alone.
const MUSTER_SLACK: f32 = 1.0;

/// A unit as the AI sees it.
#[derive(Clone, Copy, Debug)]
struct UnitView {
    id: EntityId,
    owner: PlayerId,
    x: f32,
    z: f32,
    unit_type: UnitType,
    /// `Some` for gatherers: the node they are working, and what they carry.
    gathering: Option<(Option<EntityId>, u32)>,
    moving: bool,
}

#[derive(Clone, Debug)]
struct BuildingView {
    id: EntityId,
    owner: PlayerId,
    x: f32,
    z: f32,
    building_type: BuildingType,
    /// (unit type, population) of each queued unit.
    queue: Vec<(UnitType, u32)>,
    queue_full: bool,
}

#[derive(Clone, Copy, Debug)]
struct NodeView {
    id: EntityId,
    x: f32,
    z: f32,
    resource_type: ResourceType,
    depleted: bool,
    max_gatherers: u32,
}

/// The world for one decision, with every list in sim-id order.
#[derive(Default)]
struct WorldView {
    units: Vec<UnitView>,
    buildings: Vec<BuildingView>,
    nodes: Vec<NodeView>,
}

type AiUnits<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Unit,
        Option<&'static Gatherer>,
        Option<&'static MoveTarget>,
    ),
>;

type AiBuildings<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Building,
        &'static ProductionQueue,
    ),
>;

type AiNodes<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static SimPosition,
        &'static ResourceNode,
    ),
>;

/// Let every computer player whose turn it is decide, and queue its commands
/// for the next tick.
#[allow(clippy::too_many_arguments)]
pub fn ai_system(
    mut ai: ResMut<AiPlayers>,
    mut buffer: ResMut<CommandBuffer>,
    tick: Res<TickScheduler>,
    sim_world: Res<SimWorld>,
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    units: AiUnits,
    buildings: AiBuildings,
    nodes: AiNodes,
) {
    let now = tick.tick();
    // Players decide on different ticks, so a full match spreads the work.
    let due = |player: u8, difficulty: AiDifficulty| {
        let interval = AiProfile::for_difficulty(difficulty).think_interval.max(1);
        (now + u64::from(player) * 3).is_multiple_of(interval)
    };
    if !ai.controllers.iter().any(|(id, c)| due(*id, c.difficulty)) {
        return;
    }

    let view = collect_view(&units, &buildings, &nodes);

    for (id, controller) in ai.controllers.iter_mut() {
        if !due(*id, controller.difficulty) {
            continue;
        }
        let player = PlayerId(*id);
        let Some(state) = sim_world.get_player(player) else {
            continue;
        };
        let profile = AiProfile::for_difficulty(controller.difficulty);
        for command in decide(player, &profile, state, &view, &game_data, &map.0) {
            buffer.push(StampedCommand::new(
                now + 1,
                player,
                controller.next_sequence,
                command,
            ));
            controller.next_sequence += 1;
        }
    }
}

fn collect_view(units: &AiUnits, buildings: &AiBuildings, nodes: &AiNodes) -> WorldView {
    let mut view = WorldView::default();
    for (sim, owner, pos, unit, gatherer, target) in units.iter() {
        view.units.push(UnitView {
            id: sim.id,
            owner: owner.player_id,
            x: pos.x,
            z: pos.z,
            unit_type: unit.unit_type,
            gathering: gatherer.map(|g| (g.target_node, g.carry_amount)),
            moving: target.is_some(),
        });
    }
    for (sim, owner, pos, building, queue) in buildings.iter() {
        view.buildings.push(BuildingView {
            id: sim.id,
            owner: owner.player_id,
            x: pos.x,
            z: pos.z,
            building_type: building.building_type,
            queue: queue
                .items
                .iter()
                .map(|item| (item.unit_type, item.population))
                .collect(),
            queue_full: !queue.can_queue(),
        });
    }
    for (sim, pos, node) in nodes.iter() {
        view.nodes.push(NodeView {
            id: sim.id,
            x: pos.x,
            z: pos.z,
            resource_type: node.resource_type,
            depleted: node.is_depleted(),
            max_gatherers: node.max_gatherers,
        });
    }
    // Query order follows ECS storage; decisions must not.
    view.units.sort_by_key(|unit| unit.id);
    view.buildings.sort_by_key(|building| building.id);
    view.nodes.sort_by_key(|node| node.id);
    view
}

/// One decision for `player`: put idle citizens to work, muster soldiers,
/// and spend on at most one thing.
fn decide(
    player: PlayerId,
    profile: &AiProfile,
    state: &PlayerState,
    view: &WorldView,
    game_data: &GameData,
    map: &GameMap,
) -> Vec<GameCommand> {
    let mut commands = Vec::new();

    let own_buildings = || view.buildings.iter().filter(|b| b.owner == player);
    // A player with no town center has nowhere to gather to or train from.
    let Some(home) = own_buildings().find(|b| b.building_type == BuildingType::TownCenter) else {
        return commands;
    };

    assign_gatherers(player, home, view, &mut commands);
    muster_soldiers(player, home, view, map, &mut commands);
    if let Some(command) = spend(player, profile, state, home, view, game_data, map) {
        commands.push(command);
    }
    commands
}

/// Send each idle citizen to the resource the workforce is shortest of.
fn assign_gatherers(
    player: PlayerId,
    home: &BuildingView,
    view: &WorldView,
    commands: &mut Vec<GameCommand>,
) {
    let near_home = |node: &NodeView| {
        let (dx, dz) = (node.x - home.x, node.z - home.z);
        dx * dx + dz * dz <= HOME_RANGE * HOME_RANGE
    };
    let nodes: Vec<&NodeView> = view
        .nodes
        .iter()
        .filter(|node| !node.depleted && near_home(node))
        .collect();

    // Own citizens already working each node.
    let mut workers: BTreeMap<EntityId, u32> = BTreeMap::new();
    let mut idle = Vec::new();
    for unit in view.units.iter().filter(|unit| unit.owner == player) {
        match unit.gathering {
            Some((Some(node), _)) => *workers.entry(node).or_default() += 1,
            // A citizen still carrying a load is on its way to drop it off.
            Some((None, 0)) => idle.push(unit.id),
            _ => {}
        }
    }

    for citizen in idle {
        let open =
            |node: &&&NodeView| workers.get(&node.id).copied().unwrap_or(0) < node.max_gatherers;
        let on = |resource: ResourceType| -> u32 {
            nodes
                .iter()
                .filter(|node| node.resource_type == resource)
                .map(|node| workers.get(&node.id).copied().unwrap_or(0))
                .sum()
        };

        // The resource with the fewest workers for its weight. Compared by
        // cross-multiplying, so no division; ties keep the earlier resource.
        let mut wanted: Option<(ResourceType, u32, u32)> = None;
        for (resource, weight) in GATHER_WEIGHTS {
            if !nodes
                .iter()
                .any(|node| node.resource_type == resource && open(&node))
            {
                continue;
            }
            let count = on(resource);
            if wanted.is_none_or(|(_, best_count, best_weight)| {
                count * best_weight < best_count * weight
            }) {
                wanted = Some((resource, count, weight));
            }
        }
        let Some((resource, ..)) = wanted else {
            break;
        };

        // The nearest open node of that resource; ties keep the lowest id.
        let mut nearest: Option<(&NodeView, f32)> = None;
        for node in nodes
            .iter()
            .filter(|node| node.resource_type == resource && open(node))
        {
            let (dx, dz) = (node.x - home.x, node.z - home.z);
            let distance = dx * dx + dz * dz;
            if nearest.is_none_or(|(_, best)| distance < best) {
                nearest = Some((node, distance));
            }
        }
        let Some((node, _)) = nearest else {
            break;
        };

        *workers.entry(node.id).or_default() += 1;
        commands.push(GameCommand::Gather {
            entities: vec![citizen],
            node: node.id,
        });
    }
}

/// Where the `index`-th soldier waits: rows of five below the town center.
fn muster_post(home: &BuildingView, index: usize) -> (f32, f32) {
    let (column, row) = ((index % 5) as f32, (index / 5) as f32);
    (home.x - 4.0 + column * 2.0, home.z + 8.0 + row * 2.0)
}

/// Walk soldiers that are standing around to their muster posts.
fn muster_soldiers(
    player: PlayerId,
    home: &BuildingView,
    view: &WorldView,
    map: &GameMap,
    commands: &mut Vec<GameCommand>,
) {
    let soldiers = view
        .units
        .iter()
        .filter(|unit| unit.owner == player && unit.unit_type == UnitType::Soldier);
    for (index, soldier) in soldiers.enumerate() {
        if soldier.moving {
            continue;
        }
        let (post_x, post_z) = muster_post(home, index);
        let Some((x, z)) = map.nearest_land(post_x, post_z, 4) else {
            continue;
        };
        let (dx, dz) = (soldier.x - x, soldier.z - z);
        if dx * dx + dz * dz > MUSTER_SLACK * MUSTER_SLACK {
            commands.push(GameCommand::Move {
                entities: vec![soldier.id],
                target_x: x,
                target_z: z,
            });
        }
    }
}

/// The one thing to pay for now, if anything: a citizen, then a barracks,
/// then a soldier, then (for profiles that expand) another town center.
fn spend(
    player: PlayerId,
    profile: &AiProfile,
    state: &PlayerState,
    home: &BuildingView,
    view: &WorldView,
    game_data: &GameData,
    map: &GameMap,
) -> Option<GameCommand> {
    let own_buildings = || view.buildings.iter().filter(|b| b.owner == player);
    let count_units = |unit_type: UnitType| {
        let alive = view
            .units
            .iter()
            .filter(|unit| unit.owner == player && unit.unit_type == unit_type)
            .count();
        let queued = own_buildings()
            .flat_map(|building| building.queue.iter())
            .filter(|(queued, _)| *queued == unit_type)
            .count();
        (alive + queued) as u32
    };
    // Population in use, counting units still in a queue, as the command
    // processor does.
    let committed: u32 = state.population
        + own_buildings()
            .flat_map(|building| building.queue.iter())
            .map(|(_, population)| population)
            .sum::<u32>();

    // Train one unit at a time per building, so resources are not tied up in
    // a queue while something else is needed.
    let train = |unit_type: UnitType, at: BuildingType, target: u32| -> Option<GameCommand> {
        if count_units(unit_type) >= target {
            return None;
        }
        let def = game_data.unit_defs.for_type(unit_type)?;
        let cost: ResourceBundle = def.cost.clone().into();
        if !state.can_afford(&cost) || committed + def.population > state.population_cap {
            return None;
        }
        let building = own_buildings().find(|building| {
            building.building_type == at && building.queue.is_empty() && !building.queue_full
        })?;
        Some(GameCommand::QueueUnit {
            building: building.id,
            unit_type,
        })
    };
    let build = |building_type: BuildingType, rings: std::ops::RangeInclusive<i32>| {
        if !state.can_afford(&building_type.cost()) {
            return None;
        }
        let (tile_x, tile_z) = find_site(map, building_type, home, view, rings)?;
        // The sim does not send a builder yet; name a citizen anyway.
        let builder = view
            .units
            .iter()
            .find(|unit| unit.owner == player && unit.unit_type == UnitType::Citizen)
            .map_or(EntityId::INVALID, |unit| unit.id);
        Some(GameCommand::Build {
            builder,
            building_type,
            tile_x,
            tile_z,
        })
    };

    if let Some(command) = train(
        UnitType::Citizen,
        BuildingType::TownCenter,
        profile.citizens,
    ) {
        return Some(command);
    }
    let has_barracks = own_buildings().any(|b| b.building_type == BuildingType::Barracks);
    if !has_barracks {
        // Nothing else is worth buying before the barracks stands.
        return build(BuildingType::Barracks, BARRACKS_RINGS);
    }
    if let Some(command) = train(UnitType::Soldier, BuildingType::Barracks, profile.soldiers) {
        return Some(command);
    }
    let wants_more = count_units(UnitType::Citizen) < profile.citizens
        || count_units(UnitType::Soldier) < profile.soldiers;
    if profile.expands && wants_more && committed >= state.population_cap {
        return build(BuildingType::TownCenter, EXPANSION_RINGS);
    }
    None
}

/// The first clear site for `building` around the town center, trying the
/// eight compass points of each ring from the innermost out.
fn find_site(
    map: &GameMap,
    building: BuildingType,
    home: &BuildingView,
    view: &WorldView,
    rings: std::ops::RangeInclusive<i32>,
) -> Option<(i32, i32)> {
    /// North-east first, so buildings stay off the lane below the town
    /// center where units appear and soldiers muster.
    const DIRECTIONS: [(i32, i32); 8] = [
        (1, -1),
        (-1, -1),
        (1, 0),
        (-1, 0),
        (0, -1),
        (1, 1),
        (-1, 1),
        (0, 1),
    ];
    let obstacles = || {
        let buildings = view.buildings.iter().map(|b| Obstacle {
            x: b.x,
            z: b.z,
            size: b.building_type.footprint(),
        });
        let nodes = view.nodes.iter().map(|node| Obstacle {
            x: node.x,
            z: node.z,
            size: 1,
        });
        buildings.chain(nodes)
    };
    let (home_x, home_z) = ((home.x + 0.5).floor() as i32, (home.z + 0.5).floor() as i32);
    for ring in rings {
        for (dx, dz) in DIRECTIONS {
            let (x, z) = (home_x + dx * ring, home_z + dz * ring);
            if check_site(map, building, x, z, obstacles()).is_ok() {
                return Some((x, z));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::MapKind;

    const ME: PlayerId = PlayerId(2);

    fn town_center() -> BuildingView {
        BuildingView {
            id: EntityId(1),
            owner: ME,
            x: 0.0,
            z: 0.0,
            building_type: BuildingType::TownCenter,
            queue: Vec::new(),
            queue_full: false,
        }
    }

    fn citizen(id: u64, node: Option<u64>) -> UnitView {
        UnitView {
            id: EntityId(id),
            owner: ME,
            x: 0.0,
            z: 4.0,
            unit_type: UnitType::Citizen,
            gathering: Some((node.map(EntityId), 0)),
            moving: false,
        }
    }

    fn node(id: u64, resource_type: ResourceType, x: f32) -> NodeView {
        NodeView {
            id: EntityId(id),
            x,
            z: 6.0,
            resource_type,
            depleted: false,
            max_gatherers: 4,
        }
    }

    fn base(citizens: u64) -> WorldView {
        WorldView {
            units: (0..citizens).map(|i| citizen(10 + i, None)).collect(),
            buildings: vec![town_center()],
            nodes: vec![
                node(2, ResourceType::Food, 8.0),
                node(3, ResourceType::Wood, -8.0),
                node(4, ResourceType::Gold, -10.0),
                node(5, ResourceType::Stone, 10.0),
            ],
        }
    }

    fn player(food: u32, wood: u32, gold: u32, stone: u32, population: u32) -> PlayerState {
        let mut state = PlayerState::new(ME);
        state.resources = ResourceBundle::new(food, wood, gold, stone);
        state.population = population;
        state.population_cap = 10;
        state
    }

    fn open_map() -> GameMap {
        GameMap::generate(MapKind::Open, 1, 64)
    }

    fn decide_with(
        profile: AiDifficulty,
        state: &PlayerState,
        view: &WorldView,
    ) -> Vec<GameCommand> {
        decide(
            ME,
            &AiProfile::for_difficulty(profile),
            state,
            view,
            &GameData::default(),
            &open_map(),
        )
    }

    fn gather_orders(commands: &[GameCommand]) -> Vec<(u64, u64)> {
        commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::Gather { entities, node } => Some((entities[0].0, node.0)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn harder_profiles_ask_for_more_and_decide_sooner() {
        let [easy, medium, hard] = AiDifficulty::ALL.map(AiProfile::for_difficulty);
        assert!(easy.think_interval > medium.think_interval);
        assert!(medium.think_interval > hard.think_interval);
        assert!(easy.citizens < medium.citizens && medium.citizens < hard.citizens);
        assert!(easy.soldiers < medium.soldiers && medium.soldiers < hard.soldiers);
        assert!(hard.expands && !easy.expands);
    }

    #[test]
    fn idle_citizens_are_spread_over_the_resources() {
        let view = base(7);
        let state = player(0, 0, 0, 0, 7);
        let orders = gather_orders(&decide_with(AiDifficulty::Medium, &state, &view));
        // Food, wood, gold and stone first, then the heavier weights again.
        assert_eq!(
            orders,
            vec![
                (10, 2),
                (11, 3),
                (12, 4),
                (13, 5),
                (14, 2),
                (15, 3),
                (16, 2)
            ]
        );
    }

    #[test]
    fn busy_and_loaded_citizens_are_left_alone() {
        let mut view = base(3);
        view.units[0].gathering = Some((Some(EntityId(3)), 0));
        view.units[1].gathering = Some((None, 6));
        let state = player(0, 0, 0, 0, 3);
        let orders = gather_orders(&decide_with(AiDifficulty::Medium, &state, &view));
        // Only the third citizen is free; wood already has a worker.
        assert_eq!(orders, vec![(12, 2)]);
    }

    #[test]
    fn depleted_full_and_distant_nodes_are_skipped() {
        let mut view = base(1);
        view.nodes[0].depleted = true;
        view.nodes[1].max_gatherers = 0;
        view.nodes[2].x = HOME_RANGE + 50.0;
        let state = player(0, 0, 0, 0, 1);
        let orders = gather_orders(&decide_with(AiDifficulty::Medium, &state, &view));
        assert_eq!(orders, vec![(10, 5)]);

        view.nodes[3].depleted = true;
        assert!(gather_orders(&decide_with(AiDifficulty::Medium, &state, &view)).is_empty());
    }

    #[test]
    fn trains_citizens_until_the_profile_is_met() {
        let state = player(500, 0, 0, 0, 3);
        let mut view = base(3);
        let commands = decide_with(AiDifficulty::Easy, &state, &view);
        assert!(commands.iter().any(|command| matches!(
            command,
            GameCommand::QueueUnit {
                unit_type: UnitType::Citizen,
                ..
            }
        )));

        // One in the queue counts towards the target of four, and the town
        // center is busy anyway.
        view.buildings[0].queue.push((UnitType::Citizen, 1));
        let commands = decide_with(AiDifficulty::Easy, &state, &view);
        assert!(!commands
            .iter()
            .any(|command| matches!(command, GameCommand::QueueUnit { .. })));
    }

    #[test]
    fn does_not_train_past_the_population_cap_or_its_purse() {
        let view = base(3);
        let broke = player(10, 0, 0, 0, 3);
        assert!(!decide_with(AiDifficulty::Hard, &broke, &view)
            .iter()
            .any(|command| matches!(command, GameCommand::QueueUnit { .. })));

        let full = player(500, 0, 0, 0, 10);
        assert!(!decide_with(AiDifficulty::Hard, &full, &view)
            .iter()
            .any(|command| matches!(command, GameCommand::QueueUnit { .. })));
    }

    #[test]
    fn builds_a_barracks_on_a_clear_site_then_trains_soldiers() {
        let mut view = base(4);
        // Easy wants four citizens, so the next purchase is the barracks.
        let state = player(500, 500, 500, 500, 4);
        let commands = decide_with(AiDifficulty::Easy, &state, &view);
        let site = commands
            .iter()
            .find_map(|command| match command {
                GameCommand::Build {
                    building_type: BuildingType::Barracks,
                    tile_x,
                    tile_z,
                    ..
                } => Some((*tile_x, *tile_z)),
                _ => None,
            })
            .expect("a barracks should be ordered");
        let obstacles = view.buildings.iter().map(|b| Obstacle {
            x: b.x,
            z: b.z,
            size: b.building_type.footprint(),
        });
        assert_eq!(
            check_site(
                &open_map(),
                BuildingType::Barracks,
                site.0,
                site.1,
                obstacles
            ),
            Ok(())
        );

        view.buildings.push(BuildingView {
            id: EntityId(50),
            owner: ME,
            x: site.0 as f32,
            z: site.1 as f32,
            building_type: BuildingType::Barracks,
            queue: Vec::new(),
            queue_full: false,
        });
        let commands = decide_with(AiDifficulty::Easy, &state, &view);
        assert!(commands.iter().any(|command| matches!(
            command,
            GameCommand::QueueUnit {
                building: EntityId(50),
                unit_type: UnitType::Soldier,
            }
        )));
    }

    #[test]
    fn only_hard_expands_when_out_of_population() {
        let mut view = base(8);
        view.buildings.push(BuildingView {
            id: EntityId(50),
            owner: ME,
            x: 7.0,
            z: -7.0,
            building_type: BuildingType::Barracks,
            queue: Vec::new(),
            queue_full: false,
        });
        let state = player(1000, 1000, 1000, 1000, 10);
        let expands = |difficulty| {
            decide_with(difficulty, &state, &view)
                .iter()
                .any(|command| {
                    matches!(
                        command,
                        GameCommand::Build {
                            building_type: BuildingType::TownCenter,
                            ..
                        }
                    )
                })
        };
        assert!(expands(AiDifficulty::Hard));
        assert!(!expands(AiDifficulty::Medium));
    }

    #[test]
    fn idle_soldiers_walk_to_their_own_posts() {
        let mut view = base(0);
        for id in [20, 21] {
            view.units.push(UnitView {
                id: EntityId(id),
                owner: ME,
                x: 7.0,
                z: -4.5,
                unit_type: UnitType::Soldier,
                gathering: None,
                moving: false,
            });
        }
        let state = player(0, 0, 0, 0, 2);
        let posts: Vec<(u64, f32, f32)> = decide_with(AiDifficulty::Medium, &state, &view)
            .iter()
            .filter_map(|command| match command {
                GameCommand::Move {
                    entities,
                    target_x,
                    target_z,
                } => Some((entities[0].0, *target_x, *target_z)),
                _ => None,
            })
            .collect();
        assert_eq!(posts, vec![(20, -4.0, 8.0), (21, -2.0, 8.0)]);

        // Once there, or on the way, they get no more orders.
        view.units[0].x = -4.0;
        view.units[0].z = 8.0;
        view.units[1].moving = true;
        assert!(decide_with(AiDifficulty::Medium, &state, &view).is_empty());
    }

    #[test]
    fn a_player_without_a_town_center_does_nothing() {
        let mut view = base(3);
        view.buildings.clear();
        let state = player(500, 500, 500, 500, 3);
        assert!(decide_with(AiDifficulty::Hard, &state, &view).is_empty());
    }

    #[test]
    fn other_players_units_are_not_commanded() {
        let mut view = base(2);
        view.units[1].owner = PlayerId(3);
        let state = player(0, 0, 0, 0, 1);
        let orders = gather_orders(&decide_with(AiDifficulty::Medium, &state, &view));
        assert_eq!(orders, vec![(10, 2)]);
    }
}
