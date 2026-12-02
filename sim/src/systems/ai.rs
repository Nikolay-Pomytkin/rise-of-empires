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
    check_site, tile_grid_step, AiDifficulty, BuildingDef, BuildingType, EntityId, GameCommand,
    GameMap, Occupant, OccupantKind, Placement, PlayerId, QueueKind, ResourceBundle, ResourceType,
    StampedCommand, Territory, UnitType, BORDER_RADIUS,
};

use crate::{
    components::*,
    data::GameData,
    systems::TerritoryMap,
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
    /// Whether it founds more cities (up to [`MAX_TOWNS`] town centers) once
    /// its army is at strength.
    pub expands: bool,
    /// Whether it builds what raises a city's output: a granary for its
    /// farms, a lumber mill for its lumber camps.
    pub improves: bool,
}

impl AiProfile {
    pub fn for_difficulty(difficulty: AiDifficulty) -> Self {
        match difficulty {
            AiDifficulty::Easy => Self {
                think_interval: 100,
                citizens: 4,
                soldiers: 2,
                expands: false,
                improves: false,
            },
            AiDifficulty::Medium => Self {
                think_interval: 40,
                citizens: 6,
                soldiers: 4,
                expands: false,
                improves: true,
            },
            AiDifficulty::Hard => Self {
                think_interval: 10,
                citizens: 8,
                soldiers: 12,
                expands: true,
                improves: true,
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

/// Most town centers an expanding computer player builds.
pub const MAX_TOWNS: usize = 3;

/// Citizens put on each resource, as shares of the workforce. Food pays for
/// every unit, wood for every building, stone for the larger buildings.
const WORK_WEIGHTS: [(ResourceType, u32); 3] = [
    (ResourceType::Food, 3),
    (ResourceType::Wood, 3),
    (ResourceType::Stone, 2),
];
/// Buildings are searched for this far from a town center, in tiles: its
/// borders, rounded up.
const SITE_REACH: i32 = BORDER_RADIUS as i32 + 1;
/// Buildings with no placement rule go on every third tile, which leaves a
/// path between neighbours.
const SITE_GRID: i32 = 3;
/// They also keep this far from trees and deposits, so lumber camps and
/// mines still fit beside them.
const NODE_MARGIN: f32 = 4.0;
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
    /// `Some` for citizens.
    task: Option<Task>,
    moving: bool,
}

#[derive(Clone, Debug)]
struct BuildingView {
    id: EntityId,
    owner: PlayerId,
    x: f32,
    z: f32,
    building_type: BuildingType,
    footprint: u32,
    under_construction: bool,
    /// What the building's queue holds, with each entry's population.
    /// Empty for buildings without a queue.
    queue: Vec<(QueueKind, u32)>,
    queue_full: bool,
    /// Work slots, for workplaces: fewer than the data's for a lumber camp
    /// by a small forest.
    slots: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
struct NodeView {
    id: EntityId,
    x: f32,
    z: f32,
    resource_type: ResourceType,
    /// Already worked by a workplace that claims its nodes.
    claimed: bool,
}

/// The world for one decision, with every list in sim-id order.
#[derive(Default)]
struct WorldView {
    units: Vec<UnitView>,
    buildings: Vec<BuildingView>,
    nodes: Vec<NodeView>,
}

/// What a decision reads besides the world: the rules and the land.
struct Rules<'a> {
    data: &'a GameData,
    map: &'a GameMap,
    territory: &'a Territory,
}

type AiUnits<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Unit,
        Option<&'static CitizenTask>,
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
        Option<&'static ProductionQueue>,
        Option<&'static UnderConstruction>,
        Option<&'static Workplace>,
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
    territory: Res<TerritoryMap>,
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
    let rules = Rules {
        data: &game_data,
        map: &map.0,
        territory: &territory.0,
    };

    for (id, controller) in ai.controllers.iter_mut() {
        if !due(*id, controller.difficulty) {
            continue;
        }
        let player = PlayerId(*id);
        let Some(state) = sim_world.get_player(player) else {
            continue;
        };
        let profile = AiProfile::for_difficulty(controller.difficulty);
        for command in decide(player, &profile, state, &view, &rules) {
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
    for (sim, owner, pos, unit, task, target) in units.iter() {
        view.units.push(UnitView {
            id: sim.id,
            owner: owner.player_id,
            x: pos.x,
            z: pos.z,
            unit_type: unit.unit_type,
            task: task.map(|task| task.task),
            moving: target.is_some(),
        });
    }
    let claimed: std::collections::BTreeSet<EntityId> = buildings
        .iter()
        .filter_map(|(.., workplace)| workplace)
        .flat_map(|workplace| workplace.nodes.iter().map(|node| node.0))
        .collect();
    for (sim, owner, pos, building, queue, site, workplace) in buildings.iter() {
        view.buildings.push(BuildingView {
            id: sim.id,
            owner: owner.player_id,
            x: pos.x,
            z: pos.z,
            building_type: building.building_type,
            footprint: building.footprint,
            under_construction: site.is_some(),
            queue: queue.map_or_else(Vec::new, |queue| {
                queue
                    .items
                    .iter()
                    .map(|item| (item.kind.clone(), item.population))
                    .collect()
            }),
            queue_full: queue.is_some_and(|queue| !queue.can_queue()),
            slots: workplace.map(|workplace| workplace.slots),
        });
    }
    for (sim, pos, node) in nodes.iter() {
        view.nodes.push(NodeView {
            id: sim.id,
            x: pos.x,
            z: pos.z,
            resource_type: node.resource_type,
            claimed: claimed.contains(&sim.id),
        });
    }
    // Query order follows ECS storage; decisions must not.
    view.units.sort_by_key(|unit| unit.id);
    view.buildings.sort_by_key(|building| building.id);
    view.nodes.sort_by_key(|node| node.id);
    view
}

/// One player's decision in progress: what it has seen, what it has already
/// ordered this turn, and what it can still pay for.
struct Turn<'a> {
    player: PlayerId,
    profile: &'a AiProfile,
    state: &'a PlayerState,
    view: &'a WorldView,
    rules: &'a Rules<'a>,
    commands: Vec<GameCommand>,
    /// Resources left after this turn's orders.
    budget: ResourceBundle,
    /// Citizens with nothing to do, in id order.
    idle: Vec<EntityId>,
    /// Citizens building each site, and working in each workplace.
    crew: BTreeMap<EntityId, u32>,
    /// Foundations ordered this turn. They are not in the view yet.
    laid: Vec<Foundation>,
    /// Workers taken off their job this turn to build something. The view
    /// still shows them at work.
    reassigned: Vec<EntityId>,
}

/// A foundation ordered this turn.
/// Which city improvements to consider.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Improve {
    /// Only the one for the resource there is least of in store.
    WhatIsShort,
    Everything,
}

struct Foundation {
    /// Index of its `Build` order in the turn's commands.
    command: usize,
    /// The resource its workers will produce, if it is a workplace.
    resource: Option<ResourceType>,
    /// Work slots its builders will not fill.
    open_slots: u32,
    /// The ground it takes up, for placing the next one.
    ground: Occupant,
}

/// One decision for `player`: put idle citizens to work, muster soldiers,
/// and spend on units and buildings.
fn decide(
    player: PlayerId,
    profile: &AiProfile,
    state: &PlayerState,
    view: &WorldView,
    rules: &Rules,
) -> Vec<GameCommand> {
    let mut turn = Turn {
        player,
        profile,
        state,
        view,
        rules,
        commands: Vec::new(),
        budget: state.resources,
        idle: Vec::new(),
        crew: BTreeMap::new(),
        laid: Vec::new(),
        reassigned: Vec::new(),
    };
    // A player with no finished town center has no borders to build in and
    // nowhere to train from.
    if turn.towns().next().is_none() {
        return turn.commands;
    }
    for unit in view.units.iter().filter(|unit| unit.owner == player) {
        match unit.task {
            Some(Task::Idle) => turn.idle.push(unit.id),
            Some(Task::Build(building) | Task::Work { building, .. }) => {
                *turn.crew.entry(building).or_default() += 1;
            }
            None => {}
        }
    }

    turn.resume_abandoned_sites();
    turn.employ_idle_citizens();
    turn.muster_soldiers();
    turn.spend();
    turn.commands
}

impl<'a> Turn<'a> {
    fn own_buildings(&self) -> impl Iterator<Item = &'a BuildingView> + '_ {
        let player = self.player;
        self.view
            .buildings
            .iter()
            .filter(move |b| b.owner == player)
    }

    /// Finished town centers, oldest first.
    fn towns(&self) -> impl Iterator<Item = &'a BuildingView> + '_ {
        self.own_buildings()
            .filter(|b| b.building_type == BuildingType::TownCenter && !b.under_construction)
    }

    fn def(&self, building_type: BuildingType) -> Option<&'a BuildingDef> {
        self.rules.data.building_defs.for_type(building_type)
    }

    /// The building citizens work in to produce `resource`.
    fn workplace_for(&self, resource: ResourceType) -> Option<&'a BuildingDef> {
        self.rules
            .data
            .building_defs
            .buildings
            .iter()
            .find(|def| def.work.is_some_and(|work| work.resource == resource))
    }

    fn crew_of(&self, building: EntityId) -> u32 {
        self.crew.get(&building).copied().unwrap_or(0)
    }

    /// Citizens producing `resource`, counting those still building their
    /// workplace and those joining a foundation ordered this turn.
    fn workforce(&self, resource: ResourceType) -> u32 {
        let standing: u32 = self
            .own_buildings()
            .filter(|b| {
                self.def(b.building_type)
                    .and_then(|def| def.work)
                    .is_some_and(|work| work.resource == resource)
            })
            .map(|b| self.crew_of(b.id))
            .sum();
        let slots = self
            .workplace_for(resource)
            .and_then(|def| def.work)
            .map_or(0, |work| work.slots);
        let joining: u32 = self
            .laid
            .iter()
            .filter(|laid| laid.resource == Some(resource))
            .map(|laid| slots.saturating_sub(laid.open_slots))
            .sum();
        standing + joining
    }

    /// A site nobody is building never finishes. Send it a citizen: an idle
    /// one, or failing that one taken off work.
    fn resume_abandoned_sites(&mut self) {
        let abandoned: Vec<EntityId> = self
            .own_buildings()
            .filter(|b| b.under_construction && self.crew_of(b.id) == 0)
            .map(|b| b.id)
            .collect();
        for site in abandoned {
            let Some(citizen) = self.take_builder() else {
                break;
            };
            *self.crew.entry(site).or_default() += 1;
            self.commands.push(GameCommand::Work {
                entities: vec![citizen],
                building: site,
            });
        }
    }

    /// A citizen to construct something: an idle one, or else the newest
    /// worker on the resource that can best spare one.
    fn take_builder(&mut self) -> Option<EntityId> {
        if !self.idle.is_empty() {
            return Some(self.idle.remove(0));
        }
        let mut spare: Option<(EntityId, EntityId, u32, u32)> = None;
        for unit in self.view.units.iter().filter(|u| u.owner == self.player) {
            let Some(Task::Work { building, .. }) = unit.task else {
                continue;
            };
            // Already given something to build earlier in the turn.
            if self.reassigned.contains(&unit.id) {
                continue;
            }
            let Some(resource) = self
                .view
                .buildings
                .iter()
                .find(|b| b.id == building)
                .and_then(|b| self.def(b.building_type))
                .and_then(|def| def.work)
                .map(|work| work.resource)
            else {
                continue;
            };
            let (count, weight) = (self.workforce(resource), weight_of(resource));
            // Most workers for its weight; on a tie the later citizen.
            if spare.is_none_or(|(.., best_count, best_weight)| {
                count * best_weight >= best_count * weight
            }) {
                spare = Some((unit.id, building, count, weight));
            }
        }
        let (citizen, building, ..) = spare?;
        if let Some(crew) = self.crew.get_mut(&building) {
            *crew = crew.saturating_sub(1);
        }
        self.reassigned.push(citizen);
        Some(citizen)
    }

    /// Give each idle citizen a job on the resource the workforce is
    /// shortest of: a free slot in a workplace, a place on a workplace being
    /// built, or a new workplace to build.
    fn employ_idle_citizens(&mut self) {
        for citizen in std::mem::take(&mut self.idle) {
            if !self.employ(citizen) {
                self.idle.push(citizen);
            }
        }
    }

    fn employ(&mut self, citizen: EntityId) -> bool {
        // Resources from the shortest-staffed for its weight to the best.
        // Compared by cross-multiplying, so no division; the sort is stable,
        // so ties keep the order of `WORK_WEIGHTS`.
        let mut needs: Vec<(ResourceType, u32, u32)> = WORK_WEIGHTS
            .iter()
            .map(|&(resource, weight)| (resource, self.workforce(resource), weight))
            .collect();
        needs.sort_by(|a, b| (a.1 * b.2).cmp(&(b.1 * a.2)));

        for (resource, ..) in needs {
            let Some(def) = self.workplace_for(resource) else {
                continue;
            };
            let slots = def.work.map_or(0, |work| work.slots);

            // A finished workplace with a free slot, or one under
            // construction whose builders will not fill it.
            let open = self
                .own_buildings()
                .find(|b| {
                    b.building_type == def.building_type
                        && self.crew_of(b.id) < b.slots.unwrap_or(slots)
                })
                .map(|b| b.id);
            if let Some(building) = open {
                *self.crew.entry(building).or_default() += 1;
                self.commands.push(GameCommand::Work {
                    entities: vec![citizen],
                    building,
                });
                return true;
            }

            // A foundation laid earlier this turn for the same resource.
            let joinable = self
                .laid
                .iter_mut()
                .find(|laid| laid.resource == Some(resource) && laid.open_slots > 0);
            if let Some(laid) = joinable {
                laid.open_slots -= 1;
                if let GameCommand::Build { builders, .. } = &mut self.commands[laid.command] {
                    builders.push(citizen);
                }
                return true;
            }

            // A new workplace.
            if self.lay(def, vec![citizen]) {
                return true;
            }
        }
        false
    }

    /// Order a foundation for `def` with `builders`, if it can be paid for
    /// and there is a site for it.
    fn lay(&mut self, def: &'a BuildingDef, builders: Vec<EntityId>) -> bool {
        if !self.budget.can_afford(&def.cost) {
            return false;
        }
        let Some(site) = self.find_site(def) else {
            return false;
        };
        self.lay_at(def, builders, site);
        true
    }

    /// Order a foundation for `def` on a site [`Self::find_site`] returned,
    /// and pay for it.
    fn lay_at(&mut self, def: &'a BuildingDef, builders: Vec<EntityId>, site: (i32, i32)) {
        let (tile_x, tile_z) = site;
        self.budget.subtract(&def.cost);
        let slots = self.claimable(def, site);
        self.laid.push(Foundation {
            command: self.commands.len(),
            resource: def.work.map(|work| work.resource),
            open_slots: slots.saturating_sub(builders.len() as u32),
            ground: Occupant {
                x: tile_x as f32,
                z: tile_z as f32,
                size: def.footprint,
                kind: OccupantKind::Building(def.building_type),
                owner: Some(self.player),
                claimed: false,
            },
        });
        // The AI lays buildings on whole tiles.
        self.commands.push(GameCommand::Build {
            builders,
            building_type: def.building_type,
            grid_x: tile_grid_step(tile_x),
            grid_z: tile_grid_step(tile_z),
        });
    }

    /// Walk soldiers that are standing around to their muster posts: rows of
    /// five below the first town center.
    fn muster_soldiers(&mut self) {
        let Some(home) = self.towns().next() else {
            return;
        };
        let soldiers = self
            .view
            .units
            .iter()
            .filter(|unit| unit.owner == self.player && unit.unit_type == UnitType::Soldier);
        for (index, soldier) in soldiers.enumerate() {
            if soldier.moving {
                continue;
            }
            let (post_x, post_z) = muster_post(home, index);
            let Some((x, z)) = self.rules.map.nearest_land(post_x, post_z, 4) else {
                continue;
            };
            if shared::distance(soldier.x, soldier.z, x, z) > MUSTER_SLACK {
                self.commands.push(GameCommand::Move {
                    entities: vec![soldier.id],
                    target_x: x,
                    target_z: z,
                });
            }
        }
    }

    /// Units of a type, alive or in a queue.
    fn count_units(&self, unit_type: UnitType) -> u32 {
        let alive = self
            .view
            .units
            .iter()
            .filter(|unit| unit.owner == self.player && unit.unit_type == unit_type)
            .count();
        let queued = self
            .own_buildings()
            .flat_map(|building| building.queue.iter())
            .filter(|(kind, _)| *kind == QueueKind::Unit(unit_type))
            .count();
        (alive + queued) as u32
    }

    /// Population in use, counting units still in a queue, as the command
    /// processor does.
    fn committed_population(&self) -> u32 {
        self.state.population
            + self
                .own_buildings()
                .flat_map(|building| building.queue.iter())
                .map(|(_, population)| population)
                .sum::<u32>()
    }

    /// Queue one `unit_type` if the profile wants more, a building that
    /// trains it is free, and there is food and room for it. One at a time
    /// per building, so resources are not tied up in a queue.
    fn train(&mut self, unit_type: UnitType, target: u32) -> bool {
        if self.count_units(unit_type) >= target {
            return false;
        }
        let Some(def) = self.rules.data.unit_defs.for_type(unit_type) else {
            return false;
        };
        let cost = def.cost_for(self.state.ordered(unit_type));
        if !self.budget.can_afford(&cost)
            || self.committed_population() + def.population > self.state.population_cap
        {
            return false;
        }
        let trainer = self.own_buildings().find(|building| {
            !building.under_construction
                && building.queue.is_empty()
                && !building.queue_full
                && self
                    .def(building.building_type)
                    .is_some_and(|def| def.trains.contains(&unit_type))
        });
        let Some(trainer) = trainer else {
            return false;
        };
        self.budget.subtract(&cost);
        self.commands.push(GameCommand::QueueUnit {
            building: trainer.id,
            unit_type,
        });
        true
    }

    /// Lay a building that is not a workplace, taking a citizen to build it.
    fn construct(&mut self, building_type: BuildingType) -> bool {
        self.construct_in(building_type, None)
    }

    /// [`Self::construct`], in the city of `town` if one is given.
    fn construct_in(&mut self, building_type: BuildingType, town: Option<&BuildingView>) -> bool {
        let Some(def) = self.def(building_type) else {
            return false;
        };
        // Check everything else first: a citizen is only taken off work for
        // a building that will really be laid.
        if !self.budget.can_afford(&def.cost) {
            return false;
        }
        let Some(site) = self.find_site_in(def, town) else {
            return false;
        };
        let Some(builder) = self.take_builder() else {
            return false;
        };
        self.lay_at(def, vec![builder], site);
        true
    }

    /// Spend on at most one more thing: citizens first, then a barracks once
    /// the economy is staffed, then soldiers, then (for profiles that
    /// expand) another city once the army is at strength.
    ///
    /// Profiles that improve their cities fit a granary, lumber mill and
    /// smelter around that: the one for the resource they are short of
    /// before the soldiers, the others once nothing else is wanted.
    fn spend(&mut self) {
        let citizens = self.profile.citizens;
        if self.train(UnitType::Citizen, citizens) {
            return;
        }
        if self.count_units(UnitType::Citizen) < citizens {
            // Still growing the economy: keep wood for its workplaces.
            return;
        }
        let has = |turn: &Self, building_type: BuildingType| {
            turn.own_buildings()
                .any(|b| b.building_type == building_type)
        };
        if !has(self, BuildingType::Barracks) {
            self.construct(BuildingType::Barracks);
            return;
        }
        let soldiers = self.profile.soldiers;
        if self.profile.improves && self.improve_a_city(Improve::WhatIsShort) {
            return;
        }
        if self.train(UnitType::Soldier, soldiers) {
            return;
        }
        let at_strength = self.count_units(UnitType::Soldier) >= soldiers;
        let towns = self
            .own_buildings()
            .filter(|b| b.building_type == BuildingType::TownCenter)
            .count();
        let growing = self
            .own_buildings()
            .any(|b| b.building_type == BuildingType::TownCenter && b.under_construction);
        if self.profile.expands && at_strength && !growing && towns < MAX_TOWNS {
            // Another city, for land and room to build. Whether or not it
            // can be paid for yet, the resources are spoken for.
            self.construct(BuildingType::TownCenter);
            return;
        }
        if self.profile.improves {
            self.improve_a_city(Improve::Everything);
        }
    }

    /// The town center whose city contains grid position (x, z), if it is in
    /// one of this player's cities.
    fn city_of(&self, x: f32, z: f32) -> Option<EntityId> {
        self.rules
            .territory
            .city_at(self.player, x, z)
            .map(|city| EntityId(city.id))
    }

    /// Lay one building that raises a city's output, in the oldest city that
    /// lacks it and has citizens it would help. The resource with the most
    /// workers in the city comes first. One at a time.
    fn improve_a_city(&mut self, which: Improve) -> bool {
        let boosts = |b: &BuildingView| self.def(b.building_type).and_then(|def| def.boost);
        if self
            .own_buildings()
            .any(|b| b.under_construction && boosts(b).is_some())
        {
            return false;
        }
        let improvements: Vec<&'a BuildingDef> = self
            .rules
            .data
            .building_defs
            .buildings
            .iter()
            .filter(|def| def.boost.is_some())
            .collect();
        // The boosted resource there is least of in store; on a tie, the
        // first in the data file.
        let mut short: Option<ResourceType> = None;
        for resource in improvements
            .iter()
            .filter_map(|def| Some(def.boost?.resource))
        {
            if short.is_none_or(|least| self.budget.get(resource) < self.budget.get(least)) {
                short = Some(resource);
            }
        }

        let towns: Vec<&'a BuildingView> = self.towns().collect();
        for town in towns {
            let here = |b: &BuildingView| self.city_of(b.x, b.z) == Some(town.id);
            // (workers it would help, building), most workers first. The
            // sort is stable, so ties keep the order of the data file.
            let mut wanted: Vec<(u32, BuildingType)> = improvements
                .iter()
                .filter(|def| {
                    !self
                        .own_buildings()
                        .any(|b| b.building_type == def.building_type && here(b))
                })
                .filter_map(|def| {
                    let resource = def.boost?.resource;
                    if which == Improve::WhatIsShort && short != Some(resource) {
                        return None;
                    }
                    let workers: u32 = self
                        .own_buildings()
                        .filter(|b| {
                            here(b)
                                && self
                                    .def(b.building_type)
                                    .and_then(|def| def.work)
                                    .is_some_and(|work| work.resource == resource)
                        })
                        .map(|b| self.crew_of(b.id))
                        .sum();
                    (workers > 0).then_some((workers, def.building_type))
                })
                .collect();
            wanted.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, building_type) in wanted {
                if self.construct_in(building_type, Some(town)) {
                    return true;
                }
            }
        }
        false
    }

    /// The clear site for `def` nearest a town center, oldest town first.
    fn find_site(&self, def: &BuildingDef) -> Option<(i32, i32)> {
        self.find_site_in(def, None)
    }

    /// [`Self::find_site`], limited to the city of `town` if one is given.
    fn find_site_in(&self, def: &BuildingDef, city: Option<&BuildingView>) -> Option<(i32, i32)> {
        let towns: Vec<&BuildingView> = match city {
            Some(town) => vec![town],
            None => self.towns().collect(),
        };
        // Everything that could be in the way or count for a placement rule.
        let near_a_town = |x: f32, z: f32| {
            towns
                .iter()
                .any(|town| shared::distance(x, z, town.x, town.z) <= (SITE_REACH + 8) as f32)
        };
        let occupants: Vec<Occupant> = self
            .view
            .buildings
            .iter()
            .filter(|b| near_a_town(b.x, b.z))
            .map(|b| Occupant {
                x: b.x,
                z: b.z,
                size: b.footprint,
                kind: OccupantKind::Building(b.building_type),
                owner: Some(b.owner),
                claimed: false,
            })
            .chain(
                self.view
                    .nodes
                    .iter()
                    .filter(|node| near_a_town(node.x, node.z))
                    .map(|node| Occupant {
                        x: node.x,
                        z: node.z,
                        size: node.resource_type.footprint(),
                        kind: OccupantKind::Resource(node.resource_type),
                        owner: None,
                        claimed: node.claimed,
                    }),
            )
            .chain(self.laid.iter().map(|laid| laid.ground))
            .collect();
        let free_standing = def.placement == Placement::Anywhere;

        let offsets = site_offsets();
        // (nodes it would claim, site), for workplaces that claim nodes.
        let mut best: Option<(u32, (i32, i32))> = None;
        'towns: for town in towns {
            let (home_x, home_z) = ((town.x + 0.5).floor() as i32, (town.z + 0.5).floor() as i32);
            for &(dx, dz) in &offsets {
                if free_standing {
                    // On the grid, off the lane below the town center where
                    // soldiers muster, and clear of the resources.
                    let in_lane = dz >= SITE_GRID && dx.abs() <= 2 * SITE_GRID;
                    if dx % SITE_GRID != 0 || dz % SITE_GRID != 0 || in_lane {
                        continue;
                    }
                }
                let (x, z) = (home_x + dx, home_z + dz);
                if city.is_some_and(|city| self.city_of(x as f32, z as f32) != Some(city.id)) {
                    continue;
                }
                if free_standing
                    && occupants.iter().any(|o| {
                        matches!(o.kind, OccupantKind::Resource(_))
                            && shared::distance(o.x, o.z, x as f32, z as f32) < NODE_MARGIN
                    })
                {
                    continue;
                }
                let clear = check_site(
                    self.rules.map,
                    self.rules.territory,
                    self.player,
                    def,
                    tile_grid_step(x),
                    tile_grid_step(z),
                    &occupants,
                );
                if clear.is_err() {
                    continue;
                }
                // A workplace that claims its nodes goes where it gets the
                // most; the nearest such site wins a tie.
                let Some(max) = def.work.filter(|w| w.per_node).map(|w| w.slots) else {
                    return Some((x, z));
                };
                let claims = self.claimable(def, (x, z));
                if best.is_none_or(|(most, _)| claims > most) {
                    best = Some((claims, (x, z)));
                }
                if claims >= max {
                    break 'towns;
                }
            }
        }
        best.map(|(_, site)| site)
    }

    /// How many nodes a workplace laid at `site` would claim (see
    /// `claim_nodes_system`), or its data's slots if it doesn't claim nodes.
    fn claimable(&self, def: &BuildingDef, site: (i32, i32)) -> u32 {
        let Some(work) = def.work else {
            return 0;
        };
        if !work.per_node {
            return work.slots;
        }
        let radius = match def.placement {
            Placement::NearResource { radius, .. } | Placement::NextToDeposit { radius, .. } => {
                radius
            }
            Placement::Anywhere => 0.0,
        };
        let free = self
            .view
            .nodes
            .iter()
            .filter(|n| n.resource_type == work.resource && !n.claimed)
            .map(|n| (n.id, n.x, n.z));
        shared::claim_nodes(site.0 as f32, site.1 as f32, radius, work.slots, free).len() as u32
    }
}

fn weight_of(resource: ResourceType) -> u32 {
    WORK_WEIGHTS
        .iter()
        .find(|(r, _)| *r == resource)
        .map_or(1, |(_, weight)| *weight)
}

/// Tile offsets around a town center, nearest first. Equal distances are
/// ordered by row then column, so the order is the same everywhere.
fn site_offsets() -> Vec<(i32, i32)> {
    let mut offsets: Vec<(i32, i32)> = (-SITE_REACH..=SITE_REACH)
        .flat_map(|dz| (-SITE_REACH..=SITE_REACH).map(move |dx| (dx, dz)))
        .collect();
    offsets.sort_by_key(|&(dx, dz)| (dx * dx + dz * dz, dz, dx));
    offsets
}

/// Where the `index`-th soldier waits: rows of five below the town center.
fn muster_post(home: &BuildingView, index: usize) -> (f32, f32) {
    let (column, row) = ((index % 5) as f32, (index / 5) as f32);
    (home.x - 4.0 + column * 2.0, home.z + 8.0 + row * 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{grid_position, Claim, MapKind};

    const ME: PlayerId = PlayerId(2);

    /// A town at the origin of an open map, with its borders, and whatever
    /// the test adds to it.
    struct Table {
        data: GameData,
        map: GameMap,
        territory: Territory,
        view: WorldView,
        state: PlayerState,
        next_id: u64,
    }

    impl Table {
        fn new() -> Self {
            let map = GameMap::generate(MapKind::Open, 1, 64);
            let territory = Territory::compute(
                map.half(),
                &[Claim {
                    id: 1,
                    owner: ME,
                    x: 0.0,
                    z: 0.0,
                }],
            );
            let mut state = PlayerState::new(ME);
            state.resources = ResourceBundle::new(0, 0, 0);
            state.population_cap = 10;
            let mut table = Self {
                data: GameData::default(),
                map,
                territory,
                view: WorldView::default(),
                state,
                next_id: 0,
            };
            table.building(BuildingType::TownCenter, (0.0, 0.0), false);
            // A forest inside the borders, and a stone deposit inside the city.
            for (x, z) in [(-9.0, -8.0), (-8.0, -9.0), (-10.0, -7.0), (-8.0, -7.0)] {
                table.node(ResourceType::Wood, x, z);
            }
            table.node(ResourceType::Stone, 7.0, 5.0);
            table
        }

        fn id(&mut self) -> EntityId {
            self.next_id += 1;
            EntityId(self.next_id)
        }

        fn node(&mut self, resource_type: ResourceType, x: f32, z: f32) {
            let id = self.id();
            self.view.nodes.push(NodeView {
                id,
                x,
                z,
                resource_type,
                claimed: false,
            });
        }

        fn building(&mut self, kind: BuildingType, at: (f32, f32), site: bool) -> EntityId {
            let id = self.id();
            let footprint = self.data.building_defs.for_type(kind).unwrap().footprint;
            self.view.buildings.push(BuildingView {
                id,
                owner: ME,
                x: at.0,
                z: at.1,
                building_type: kind,
                footprint,
                under_construction: site,
                queue: Vec::new(),
                queue_full: false,
                slots: None,
            });
            id
        }

        fn unit(&mut self, unit_type: UnitType, task: Option<Task>) -> EntityId {
            let id = self.id();
            self.view.units.push(UnitView {
                id,
                owner: ME,
                x: 0.0,
                z: 4.0,
                unit_type,
                task,
                moving: false,
            });
            self.state.population += 1;
            id
        }

        fn citizen(&mut self, task: Task) -> EntityId {
            self.unit(UnitType::Citizen, Some(task))
        }

        fn worker(&mut self, building: EntityId, slot: u32) -> EntityId {
            self.citizen(Task::Work { building, slot })
        }

        fn resources(&mut self, food: u32, wood: u32, stone: u32) {
            self.state.resources = ResourceBundle::new(food, wood, stone);
        }

        fn decide(&self, difficulty: AiDifficulty) -> Vec<GameCommand> {
            decide(
                ME,
                &AiProfile::for_difficulty(difficulty),
                &self.state,
                &self.view,
                &Rules {
                    data: &self.data,
                    map: &self.map,
                    territory: &self.territory,
                },
            )
        }

        fn occupants(&self) -> Vec<Occupant> {
            let buildings = self.view.buildings.iter().map(|b| Occupant {
                x: b.x,
                z: b.z,
                size: b.footprint,
                kind: OccupantKind::Building(b.building_type),
                owner: Some(b.owner),
                claimed: false,
            });
            let nodes = self.view.nodes.iter().map(|n| Occupant {
                x: n.x,
                z: n.z,
                size: n.resource_type.footprint(),
                kind: OccupantKind::Resource(n.resource_type),
                owner: None,
                claimed: n.claimed,
            });
            buildings.chain(nodes).collect()
        }

        /// The foundations in `commands`, each checked against the sim's own
        /// placement rules.
        fn foundations(&self, commands: &[GameCommand]) -> Vec<(BuildingType, Vec<EntityId>)> {
            commands
                .iter()
                .filter_map(|command| match command {
                    GameCommand::Build {
                        builders,
                        building_type,
                        grid_x,
                        grid_z,
                    } => {
                        let def = self.data.building_defs.for_type(*building_type).unwrap();
                        assert_eq!(
                            check_site(
                                &self.map,
                                &self.territory,
                                ME,
                                def,
                                *grid_x,
                                *grid_z,
                                &self.occupants()
                            ),
                            Ok(()),
                            "{building_type:?} at grid ({grid_x}, {grid_z})"
                        );
                        Some((*building_type, builders.clone()))
                    }
                    _ => None,
                })
                .collect()
        }
    }

    fn work_orders(commands: &[GameCommand]) -> Vec<(EntityId, EntityId)> {
        commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::Work { entities, building } => Some((entities[0], *building)),
                _ => None,
            })
            .collect()
    }

    fn trains(commands: &[GameCommand], wanted: UnitType) -> bool {
        commands.iter().any(|command| {
            matches!(command, GameCommand::QueueUnit { unit_type, .. } if *unit_type == wanted)
        })
    }

    #[test]
    fn harder_profiles_ask_for_more_and_decide_sooner() {
        let [easy, medium, hard] = AiDifficulty::ALL.map(AiProfile::for_difficulty);
        assert!(easy.think_interval > medium.think_interval);
        assert!(medium.think_interval > hard.think_interval);
        assert!(easy.citizens < medium.citizens && medium.citizens < hard.citizens);
        assert!(easy.soldiers < medium.soldiers && medium.soldiers < hard.soldiers);
        assert!(hard.expands && !easy.expands);
        assert!(hard.improves && medium.improves && !easy.improves);
    }

    #[test]
    fn the_first_citizens_start_a_workplace_for_each_resource() {
        let mut table = Table::new();
        // Farms and mines are paid in wood, lumber camps in food.
        table.resources(100, 300, 0);
        let crew: Vec<EntityId> = (0..3).map(|_| table.citizen(Task::Idle)).collect();

        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(
            table.foundations(&commands),
            vec![
                (BuildingType::Farm, vec![crew[0]]),
                (BuildingType::LumberCamp, vec![crew[1]]),
                (BuildingType::Mine, vec![crew[2]]),
            ]
        );
        assert!(work_orders(&commands).is_empty());

        // Foundations laid in one turn leave each other room.
        let sites: Vec<(f32, f32)> = commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::Build { grid_x, grid_z, .. } => Some(grid_position(*grid_x, *grid_z)),
                _ => None,
            })
            .collect();
        for (i, a) in sites.iter().enumerate() {
            for b in &sites[..i] {
                // Every workplace is two tiles across.
                assert!((a.0 - b.0).abs() >= 2.0 || (a.1 - b.1).abs() >= 2.0);
            }
        }
    }

    #[test]
    fn foundations_stop_when_the_wood_runs_out() {
        let mut table = Table::new();
        // Enough for a farm and a lumber camp, not for the mine as well.
        table.resources(100, 150, 0);
        let crew: Vec<EntityId> = (0..3).map(|_| table.citizen(Task::Idle)).collect();
        let commands = table.decide(AiDifficulty::Medium);
        // The third citizen joins the farm, which has a second slot.
        assert_eq!(
            table.foundations(&commands),
            vec![
                (BuildingType::Farm, vec![crew[0], crew[2]]),
                (BuildingType::LumberCamp, vec![crew[1]]),
            ]
        );
    }

    #[test]
    fn each_resource_gets_its_workplace_in_turn() {
        let mut table = Table::new();
        table.resources(100, 300, 0);
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        let third = table.citizen(Task::Idle);

        // Wood is next, and a lumber camp must stand by the forest.
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(
            table.foundations(&commands),
            vec![(BuildingType::LumberCamp, vec![third])]
        );

        // With wood staffed too, the next citizen goes to stone: a mine by
        // the deposit.
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        table.view.units.last_mut().unwrap().task = Some(Task::Work {
            building: camp,
            slot: 0,
        });
        let fourth = table.citizen(Task::Idle);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(
            table.foundations(&commands),
            vec![(BuildingType::Mine, vec![fourth])]
        );
    }

    #[test]
    fn idle_citizens_take_free_slots_before_anything_new_is_built() {
        let mut table = Table::new();
        table.resources(0, 300, 0);
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        let mine = table.building(BuildingType::Mine, (5.0, 4.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        table.worker(camp, 0);
        table.worker(mine, 0);
        let idle = table.citizen(Task::Idle);

        // Food is shortest for its weight but the farm is full; wood is next
        // and the camp has room.
        let commands = table.decide(AiDifficulty::Easy);
        assert_eq!(work_orders(&commands), vec![(idle, camp)]);
        assert!(table.foundations(&commands).is_empty());
    }

    #[test]
    fn a_citizen_joins_a_workplace_under_construction() {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), true);
        table.citizen(Task::Build(farm));
        let idle = table.citizen(Task::Idle);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(work_orders(&commands), vec![(idle, farm)]);
    }

    #[test]
    fn without_wood_idle_citizens_take_what_work_there_is() {
        let mut table = Table::new();
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        let idle = table.citizen(Task::Idle);
        // No wood for a farm, so the citizen cuts some.
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(work_orders(&commands), vec![(idle, camp)]);
    }

    #[test]
    fn an_abandoned_site_gets_a_builder_back() {
        let mut table = Table::new();
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        let barracks = table.building(BuildingType::Barracks, (6.0, -6.0), true);
        let worker = table.worker(camp, 0);
        // Nobody is idle, so the worker is taken off the camp.
        let commands = table.decide(AiDifficulty::Easy);
        assert_eq!(work_orders(&commands), vec![(worker, barracks)]);
    }

    #[test]
    fn two_abandoned_sites_get_two_different_builders() {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let first = table.worker(farm, 0);
        let second = table.worker(farm, 1);
        let barracks = table.building(BuildingType::Barracks, (6.0, -6.0), true);
        let library = table.building(BuildingType::Library, (-6.0, 0.0), true);

        // Both farmers are needed: one citizen can't build two sites.
        let commands = table.decide(AiDifficulty::Easy);
        assert_eq!(
            work_orders(&commands),
            vec![(second, barracks), (first, library)]
        );
    }

    #[test]
    fn trains_citizens_until_the_profile_is_met() {
        let mut table = Table::new();
        table.resources(500, 0, 0);
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        assert!(trains(&table.decide(AiDifficulty::Easy), UnitType::Citizen));

        // Easy wants four. Two alive and two queued is enough, and the town
        // center is busy anyway.
        table.view.buildings[0].queue = vec![
            (QueueKind::Unit(UnitType::Citizen), 1),
            (QueueKind::Unit(UnitType::Citizen), 1),
        ];
        assert!(!trains(
            &table.decide(AiDifficulty::Easy),
            UnitType::Citizen
        ));
    }

    #[test]
    fn does_not_train_past_the_population_cap_or_its_purse() {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        table.worker(farm, 0);
        table.resources(10, 0, 0);
        assert!(!trains(
            &table.decide(AiDifficulty::Hard),
            UnitType::Citizen
        ));

        table.resources(500, 0, 0);
        table.state.population = 10;
        assert!(!trains(
            &table.decide(AiDifficulty::Hard),
            UnitType::Citizen
        ));
    }

    /// A staffed economy with as many citizens as easy asks for.
    fn settled() -> (Table, EntityId, EntityId) {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        table.worker(camp, 0);
        let last = table.worker(camp, 1);
        (table, camp, last)
    }

    #[test]
    fn builds_a_barracks_once_the_economy_is_staffed_then_trains_soldiers() {
        let (mut table, _, last) = settled();
        table.resources(500, 500, 500);
        // Everyone is at work, so the newest wood cutter builds it: wood has
        // the most workers for its weight.
        let commands = table.decide(AiDifficulty::Easy);
        assert_eq!(
            table.foundations(&commands),
            vec![(BuildingType::Barracks, vec![last])]
        );
        assert!(!trains(&commands, UnitType::Soldier));

        // Under construction it trains nothing, and no second one is laid.
        let barracks = table.building(BuildingType::Barracks, (6.0, -6.0), true);
        table.citizen(Task::Build(barracks));
        table.state.population -= 1; // the builder is one of the four
        table.view.units.remove(3);
        let commands = table.decide(AiDifficulty::Easy);
        assert!(table.foundations(&commands).is_empty());
        assert!(!trains(&commands, UnitType::Soldier));

        table.view.buildings.last_mut().unwrap().under_construction = false;
        let commands = table.decide(AiDifficulty::Easy);
        assert!(commands.iter().any(|command| matches!(
            command,
            GameCommand::QueueUnit { building, unit_type: UnitType::Soldier } if *building == barracks
        )));
    }

    #[test]
    fn no_barracks_while_citizens_are_still_wanted() {
        let (mut table, ..) = settled();
        // Medium wants six citizens and has four, with no food to train more.
        table.resources(0, 500, 500);
        let commands = table.decide(AiDifficulty::Medium);
        assert!(table.foundations(&commands).is_empty());
    }

    /// A staffed economy with as many citizens as `difficulty` asks for, and
    /// a finished barracks. Returns the table, the farm and the lumber camp.
    fn garrisoned(difficulty: AiDifficulty) -> (Table, EntityId, EntityId) {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        let profile = AiProfile::for_difficulty(difficulty);
        let mine = table.building(BuildingType::Mine, (5.0, 4.0), false);
        for extra in 0..profile.citizens.saturating_sub(2) {
            // Three to the camp, anyone after that to the mine.
            match extra {
                0..3 => table.worker(camp, extra),
                _ => table.worker(mine, extra - 3),
            };
        }
        table.building(BuildingType::Barracks, (6.0, -6.0), false);
        (table, farm, camp)
    }

    fn laid(table: &Table, commands: &[GameCommand]) -> Vec<BuildingType> {
        table
            .foundations(commands)
            .into_iter()
            .map(|(kind, _)| kind)
            .collect()
    }

    #[test]
    fn only_hard_founds_more_cities_once_its_army_is_ready() {
        let expands = |difficulty: AiDifficulty, towns: usize| {
            let (mut table, ..) = garrisoned(difficulty);
            // The city already has its improvements and the army is full.
            table.building(BuildingType::Granary, (3.0, -6.0), false);
            table.building(BuildingType::LumberMill, (-6.0, 0.0), false);
            table.building(BuildingType::Smelter, (-3.0, 6.0), false);
            for _ in 0..AiProfile::for_difficulty(difficulty).soldiers {
                table.unit(UnitType::Soldier, None);
            }
            for i in 1..towns {
                table.building(BuildingType::TownCenter, (40.0 * i as f32, 0.0), false);
            }
            table.resources(1000, 1000, 1000);
            let commands = table.decide(difficulty);
            laid(&table, &commands).contains(&BuildingType::TownCenter)
        };
        assert!(expands(AiDifficulty::Hard, 1));
        assert!(!expands(AiDifficulty::Medium, 1));
        // Up to its limit, and no further.
        assert!(!expands(AiDifficulty::Hard, MAX_TOWNS));
    }

    #[test]
    fn the_improvement_for_the_short_resource_comes_before_soldiers() {
        let (mut table, ..) = garrisoned(AiDifficulty::Medium);
        // Plenty of food and stone, little wood: a lumber mill, inside the
        // city.
        table.resources(500, 150, 400);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::LumberMill]);
        assert!(!trains(&commands, UnitType::Soldier));

        // Short of food instead: a granary.
        table.resources(100, 500, 400);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Granary]);

        // Short of stone: a smelter, which helps the mine in the city.
        table.resources(500, 500, 100);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Smelter]);
    }

    #[test]
    fn the_other_improvement_waits_until_the_army_is_trained() {
        let (mut table, ..) = garrisoned(AiDifficulty::Medium);
        table.building(BuildingType::LumberMill, (-6.0, 0.0), false);
        table.resources(500, 150, 50);

        // Wood is still the short one and has its mill: soldiers come next.
        let commands = table.decide(AiDifficulty::Medium);
        assert!(laid(&table, &commands).is_empty());
        assert!(trains(&commands, UnitType::Soldier));

        // With the army at strength there is nothing else to buy.
        for _ in 0..AiProfile::for_difficulty(AiDifficulty::Medium).soldiers {
            table.unit(UnitType::Soldier, None);
        }
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Granary]);

        // One of each per city, and none after that.
        table.building(BuildingType::Granary, (3.0, -6.0), false);
        let commands = table.decide(AiDifficulty::Medium);
        assert!(laid(&table, &commands).is_empty());
    }

    #[test]
    fn improvements_go_up_one_at_a_time_and_only_where_they_help() {
        let (mut table, farm, _) = garrisoned(AiDifficulty::Medium);
        for _ in 0..AiProfile::for_difficulty(AiDifficulty::Medium).soldiers {
            table.unit(UnitType::Soldier, None);
        }
        table.resources(500, 500, 500);

        // A lumber mill is going up: the granary waits for it.
        let mill = table.building(BuildingType::LumberMill, (-6.0, 0.0), true);
        table.citizen(Task::Build(mill));
        assert!(laid(&table, &table.decide(AiDifficulty::Medium)).is_empty());
        table.view.buildings.last_mut().unwrap().under_construction = false;
        assert_eq!(
            laid(&table, &table.decide(AiDifficulty::Medium)),
            vec![BuildingType::Granary]
        );

        // A farm nobody works gains nothing from a granary.
        for unit in &mut table.view.units {
            if matches!(unit.task, Some(Task::Work { building, .. }) if building == farm) {
                unit.task = None;
                unit.unit_type = UnitType::Soldier;
            }
        }
        assert!(!laid(&table, &table.decide(AiDifficulty::Medium)).contains(&BuildingType::Granary));
    }

    #[test]
    fn easy_leaves_its_city_unimproved() {
        let (mut table, ..) = garrisoned(AiDifficulty::Easy);
        for _ in 0..AiProfile::for_difficulty(AiDifficulty::Easy).soldiers {
            table.unit(UnitType::Soldier, None);
        }
        table.resources(1000, 1000, 1000);
        let commands = table.decide(AiDifficulty::Easy);
        assert!(laid(&table, &commands).is_empty());
    }

    #[test]
    fn idle_soldiers_walk_to_their_own_posts() {
        let mut table = Table::new();
        let first = table.unit(UnitType::Soldier, None);
        let second = table.unit(UnitType::Soldier, None);
        let posts: Vec<(EntityId, f32, f32)> = table
            .decide(AiDifficulty::Medium)
            .iter()
            .filter_map(|command| match command {
                GameCommand::Move {
                    entities,
                    target_x,
                    target_z,
                } => Some((entities[0], *target_x, *target_z)),
                _ => None,
            })
            .collect();
        assert_eq!(posts, vec![(first, -4.0, 8.0), (second, -2.0, 8.0)]);

        // Once there, or on the way, they get no more orders.
        table.view.units[0].x = -4.0;
        table.view.units[0].z = 8.0;
        table.view.units[1].moving = true;
        assert!(table.decide(AiDifficulty::Medium).is_empty());
    }

    #[test]
    fn a_player_without_a_finished_town_center_does_nothing() {
        let mut table = Table::new();
        table.resources(500, 500, 500);
        table.citizen(Task::Idle);
        table.view.buildings[0].under_construction = true;
        assert!(table.decide(AiDifficulty::Hard).is_empty());
    }

    #[test]
    fn other_players_units_and_buildings_are_not_used() {
        let mut table = Table::new();
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        table.view.buildings.last_mut().unwrap().owner = PlayerId(3);
        let theirs = table.citizen(Task::Idle);
        table.view.units.last_mut().unwrap().owner = PlayerId(3);
        let commands = table.decide(AiDifficulty::Medium);
        assert!(commands.is_empty(), "{commands:?} ({theirs:?}, {camp:?})");
    }
}
