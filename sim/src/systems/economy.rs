//! The citizen economy: borders, construction, work, attrition.
//!
//! Citizens construct buildings and work inside them:
//! - A `Build` order lays a foundation ([`UnderConstruction`]); every citizen
//!   standing at it adds progress each tick.
//! - Finished farms, lumber camps and mines are [`Workplace`]s; each citizen
//!   working there produces a steady share of the resource.
//! - Every finished town center claims the land around it ([`TerritoryMap`]);
//!   players build only inside their borders, and enemy units inside them
//!   suffer attrition (scouts are immune). Each town center is also a city
//!   with a smaller border; a city's granary or lumber mill boosts the farms
//!   or lumber camps in it.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use shared::{
    push_borders, Bastion, BuildingDef, BuildingType, Claim, Domain, EntityId, EntitySnapshot,
    EntityType, LandRegions, NodeClaim, Placement, PlayerId, QueueKind, RallyPoint, ResourceBundle,
    ResourceType, Territory, UnitType,
};

use crate::components::*;
use crate::data::{GameData, PlayerModifiers};
use crate::world::{SimWorld, WorldMap};
use crate::TickScheduler;

/// Hit points an enemy unit loses each second inside someone's borders.
pub const ATTRITION_PER_SECOND: u32 = 1;

/// A wounded unit inside its own borders gets back this many thousandths of
/// its hit points each second (at least one): attrition's opposite, slow
/// enough that it mends between fights, not during one.
pub const HEAL_PER_MILLE_PER_SECOND: u32 = 5;

/// Hit points a unit with `max` of them gets back in a second at home.
pub fn heal_per_second(max: u32) -> u32 {
    (u64::from(max) * u64::from(HEAL_PER_MILLE_PER_SECOND))
        .div_ceil(1000)
        .max(1) as u32
}

/// Citizens closer than this to their goal have arrived, in tiles.
const ARRIVAL: f32 = 0.15;

/// Every player's borders, recomputed when town centers change.
#[derive(Resource, Default)]
pub struct TerritoryMap(pub Territory);

// -----------------------------------------------------------------------------
// Where citizens stand
// -----------------------------------------------------------------------------

/// Where a builder stands for a site centred on `site` with `footprint`
/// tiles: the point just inside the site's edge nearest the builder, which is
/// always on the site's dry land.
pub fn build_spot(site: (f32, f32), footprint: u32, builder: (f32, f32)) -> (f32, f32) {
    let h = (footprint as f32 / 2.0 - 0.15).max(0.0);
    (
        builder.0.clamp(site.0 - h, site.0 + h),
        builder.1.clamp(site.1 - h, site.1 + h),
    )
}

/// Where the worker in `slot` stands at a workplace, and what they face.
///
/// - Farm: in the field, facing along it.
/// - Oil well: on the deck around the seep, facing the equipment.
/// - Lumber camp and mine: where the workplace's claim for the slot says,
///   right beside their own tree or mountain peak, facing it (see
///   [`shared::claim_nodes`]: a spot they can walk to).
///
/// Falls back to the building itself when the spot would be in water.
pub fn work_spot(
    def: &BuildingDef,
    building: (f32, f32),
    slot: u32,
    claims: &[NodeClaim],
    map: &WorldMap,
) -> ((f32, f32), (f32, f32)) {
    let (bx, bz) = building;
    let spot = match def.building_type {
        BuildingType::LumberCamp | BuildingType::Mine => NodeClaim::spots(claims)
            .nth(slot as usize)
            .unwrap_or(((bx, bz), (bx + 1.0, bz))),
        BuildingType::OilWell => {
            // Stand on the two near edges of the three-tile deck, clear
            // of the solid seep. Spread the five stations across x - z
            // so the crew stays visible in front of the derrick.
            let stations = [
                ((-1.2, -0.15), (-0.65, 0.0)),  // winding wheel
                ((-0.35, -1.2), (-0.35, -0.6)), // front trestle
                ((-1.2, 0.75), (-0.6, 0.6)),    // left trestle
                ((0.45, -1.2), (0.75, -0.75)),  // pitch jars
                ((-1.2, -1.2), (-0.8, -0.8)),   // casks
            ];
            let ((x, z), (fx, fz)) = stations[slot as usize % stations.len()];
            ((bx + x, bz + z), (bx + fx, bz + fz))
        }
        _ => {
            // In the field, side by side as the camera sees it: the first
            // two at about the same depth (x + z), a tile and a half apart
            // across the screen (x - z), so neither hides the other.
            let h = (def.footprint as f32 / 2.0 - 0.4).max(0.0);
            let offsets = [
                (-h * 0.9, h * 0.6),
                (h * 0.5, -h * 0.9),
                (-h * 0.2, -h),
                (h, h * 0.2),
            ];
            let (ox, oz) = offsets[slot as usize % offsets.len()];
            ((bx + ox, bz + oz), (bx + ox + 1.0, bz + oz))
        }
    };
    let (goal, facing) = spot;
    if map.0.is_land(goal.0, goal.1) {
        (goal, facing)
    } else {
        ((bx, bz), facing)
    }
}

/// Assign a citizen to build `site`.
pub fn assign_build(
    task: &mut CitizenTask,
    site: EntityId,
    site_pos: (f32, f32),
    footprint: u32,
    citizen: (f32, f32),
) {
    *task = CitizenTask {
        task: Task::Build(site),
        goal: build_spot(site_pos, footprint, citizen),
        facing: site_pos,
        arrived: false,
    };
}

/// Work slots in use, per building, from the citizens' tasks.
pub fn occupied_slots<'a>(
    tasks: impl Iterator<Item = &'a CitizenTask>,
) -> BTreeMap<EntityId, Vec<u32>> {
    let mut slots: BTreeMap<EntityId, Vec<u32>> = BTreeMap::new();
    for task in tasks {
        if let Task::Work { building, slot } = task.task {
            slots.entry(building).or_default().push(slot);
        }
    }
    slots
}

/// The first free slot at a workplace with `slots` slots, if any.
pub fn free_slot(used: Option<&Vec<u32>>, slots: u32) -> Option<u32> {
    (0..slots).find(|slot| used.is_none_or(|used| !used.contains(slot)))
}

// -----------------------------------------------------------------------------
// Systems
// -----------------------------------------------------------------------------

/// Recompute only when the finished towns or their border bonuses change.
pub fn territory_system(
    mut territory: ResMut<TerritoryMap>,
    map: Res<WorldMap>,
    modifiers: Res<PlayerModifiers>,
    game_data: Res<GameData>,
    buildings: Query<(&SimEntity, &Owner, &SimPosition, &Building), Without<UnderConstruction>>,
) {
    let claims = building_claims(
        buildings.iter().map(|(entity, owner, pos, building)| {
            (
                entity.id,
                owner.player_id,
                building.building_type,
                pos.x,
                pos.z,
            )
        }),
        &game_data,
        |owner| modifiers.get(owner).reach(),
    );
    if claims != territory.0.claims() || territory.0.half() != map.0.half() {
        territory.0 = Territory::compute(map.0.half(), &claims);
    }
}

/// Tiles a finished building of `def` pushes its city's border out, for an
/// owner whose religion adds `temple_push` to a temple's
/// ([`crate::Reach`]).
pub fn border_push(def: &shared::BuildingDef, temple_push: u32) -> u32 {
    if def.arms_city.is_some() {
        def.border_push + temple_push
    } else {
        def.border_push
    }
}

/// Reconstruct the same national borders as the sim from a client snapshot.
pub fn snapshot_claims(
    entities: &[EntitySnapshot],
    data: &GameData,
    reach: impl Fn(PlayerId) -> crate::Reach,
) -> Vec<Claim> {
    let finished = entities.iter().filter_map(|e| {
        let EntityType::Building(kind) = e.entity_type else {
            return None;
        };
        e.construction
            .is_none()
            .then_some((e.id, e.owner?, kind, e.position[0], e.position[2]))
    });
    building_claims(finished, data, reach)
}

/// Both live and snapshot callers supply finished buildings. Apply all city
/// bonuses before measuring frontier castles against the resulting border.
fn building_claims(
    buildings: impl Iterator<Item = (EntityId, PlayerId, BuildingType, f32, f32)>,
    data: &GameData,
    reach: impl Fn(PlayerId) -> crate::Reach,
) -> Vec<Claim> {
    let mut claims = Vec::new();
    let mut bastions = Vec::new();
    let mut castles = Vec::new();
    for (id, owner, kind, x, z) in buildings {
        if kind == BuildingType::TownCenter {
            claims.push(Claim {
                radius: reach(owner).radius,
                ..Claim::new(id.0, owner, x, z)
            });
        }
        if kind == BuildingType::Castle {
            castles.push((id, owner, x, z));
        }
        let Some(def) = data.building_defs.for_type(kind) else {
            continue;
        };
        let push = border_push(def, reach(owner).temple_push);
        if push > 0 {
            bastions.push(Bastion {
                owner,
                x,
                z,
                tiles: push as f32,
            });
        }
    }
    // The strongest bonus wins regardless of the order of the buildings.
    push_borders(&mut claims, &bastions);
    let towns = claims.len();
    for (id, owner, x, z) in castles {
        if let Some(frontier) = Claim::frontier(&claims[..towns], id.0, owner, x, z) {
            claims.push(frontier);
        }
    }
    claims.sort_by_key(Claim::priority);
    claims
}

/// Walk citizens to their task and notice when they arrive. A citizen whose
/// building is gone, or who can't reach it (water in the way), goes idle.
#[allow(clippy::type_complexity)]
pub fn citizen_system(
    mut commands: Commands,
    sim_world: Res<SimWorld>,
    mut citizens: Query<(
        Entity,
        &Owner,
        &SimPosition,
        &mut CitizenTask,
        Option<&MoveTarget>,
        Option<&mut Velocity>,
        Option<&Combatant>,
    )>,
    buildings: Query<
        (
            &Owner,
            &Health,
            Option<&UnderConstruction>,
            Option<&Workplace>,
            Has<Assimilating>,
        ),
        With<Building>,
    >,
) {
    for (entity, owner, pos, mut task, move_target, velocity, combat) in citizens.iter_mut() {
        // The bell admits citizens at the walls and handles blocked routes.
        if matches!(task.task, Task::Shelter { .. }) {
            continue;
        }
        let Some(building) = task.building() else {
            continue;
        };
        let state = sim_world
            .get_bevy_entity(building)
            .and_then(|e| buildings.get(e).ok())
            // A building taken by another player is no longer theirs to
            // build, work or mend.
            .filter(|(o, ..)| o.player_id == owner.player_id);
        let still_valid = match (task.task, state) {
            (Task::Build(_), Some((_, _, Some(_), _, _))) => true,
            (Task::Work { .. }, Some((_, _, None, Some(_), _))) => true,
            (Task::Repair(_), Some((_, health, None, _, assimilating))) => {
                !assimilating && !health.is_full()
            }
            _ => false,
        };
        if !still_valid {
            *task = CitizenTask::idle();
            continue;
        }
        // Fighting: combat_system walks it, and it goes back afterwards.
        if task.arrived || combat.is_some_and(|c| c.target.is_some()) {
            continue;
        }
        let (gx, gz) = task.goal;
        if shared::distance(pos.x, pos.z, gx, gz) < ARRIVAL {
            task.arrived = true;
            commands.entity(entity).remove::<MoveTarget>();
            if let Some(mut velocity) = velocity {
                *velocity = Velocity::zero();
            }
        } else if move_target.is_none() {
            // Movement dropped the target: the way is blocked by water.
            *task = CitizenTask::idle();
        }
    }
}

/// How far the builders of a finished piece of wall look for the next piece
/// to build, in tiles.
pub const WALL_HOP: f32 = 12.0;

/// Builders standing at a site add progress; finished buildings start work,
/// and the builders of a piece of wall go on to the next.
#[allow(clippy::type_complexity)]
pub fn construction_system(
    mut commands: Commands,
    mut sim_world: ResMut<SimWorld>,
    game_data: Res<GameData>,
    modifiers: Res<PlayerModifiers>,
    map: Res<WorldMap>,
    mut sites: Query<
        (
            Entity,
            &SimEntity,
            &Owner,
            &Building,
            &SimPosition,
            &mut UnderConstruction,
            &mut Health,
            Option<&Workplace>,
        ),
        Without<Assimilating>,
    >,
    mut damaged: Query<
        (
            &SimEntity,
            &Owner,
            &Building,
            &SimPosition,
            &mut Health,
            Option<&Workplace>,
        ),
        (Without<UnderConstruction>, Without<Assimilating>),
    >,
    mut citizens: Query<
        (&SimEntity, &mut CitizenTask, &SimPosition, Has<OrderQueue>),
        Without<Building>,
    >,
) {
    let mut builders: BTreeMap<EntityId, u32> = BTreeMap::new();
    let mut repairers: BTreeMap<EntityId, u32> = BTreeMap::new();
    for (_, task, ..) in citizens.iter() {
        match (task.task, task.arrived) {
            (Task::Build(site), true) => *builders.entry(site).or_default() += 1,
            (Task::Repair(building), true) => *repairers.entry(building).or_default() += 1,
            _ => {}
        }
    }

    // (site, owner, type, position, its workplace's slots and work nodes)
    let mut finished: Vec<(
        EntityId,
        PlayerId,
        BuildingType,
        (f32, f32),
        Option<Workplace>,
    )> = Vec::new();
    // Buildings mended to full this tick: their population was counted
    // when they were first finished.
    let mut repaired: Vec<EntityId> = Vec::new();
    // Wonders that would be finished this tick, by type: only the first laid
    // (lowest id) of each is. The others stop a step short, and
    // `wonder_system` takes them down.
    // What each site gains this tick: its builders, up to the most it takes
    // (more add nothing), at its owner's building speed.
    let gain = |id: EntityId, kind: BuildingType, owner: PlayerId| -> u32 {
        let most = game_data
            .building_defs
            .for_type(kind)
            .and_then(|def| def.max_builders)
            .unwrap_or(u32::MAX);
        let count = builders.get(&id).copied().unwrap_or(0).min(most);
        let bonus = modifiers.get(owner).build_speed_bonus.max(0) as u32;
        count * (100 + bonus)
    };
    let mut wonders_done: BTreeMap<BuildingType, EntityId> = BTreeMap::new();
    for (_, sim_entity, owner, building, _, site, ..) in sites.iter() {
        let kind = building.building_type;
        let wonder = game_data
            .building_defs
            .for_type(kind)
            .is_some_and(|def| def.is_wonder());
        let step = gain(sim_entity.id, kind, owner.player_id);
        if wonder && step > 0 && site.progress + step >= site.total {
            let first = wonders_done.entry(kind).or_insert(sim_entity.id);
            *first = (*first).min(sim_entity.id);
        }
    }
    for (entity, sim_entity, owner, building, pos, mut site, mut health, workplace) in
        sites.iter_mut()
    {
        let step = gain(sim_entity.id, building.building_type, owner.player_id);
        if step == 0 {
            continue;
        }
        site.progress = (site.progress + step).min(site.total);
        if site.progress >= site.total
            && wonders_done
                .get(&building.building_type)
                .is_some_and(|first| *first != sim_entity.id)
        {
            site.progress = site.total - 1;
        }
        // Hit points grow with the building, from a tenth to full.
        health.current = shared::foundation_health(health.max, (site.progress, site.total));
        if site.progress >= site.total {
            health.current = health.max;
            commands.entity(entity).remove::<UnderConstruction>();
            finished.push((
                sim_entity.id,
                owner.player_id,
                building.building_type,
                (pos.x, pos.z),
                workplace.cloned(),
            ));
        }
    }
    // Repairs: each citizen mends as much a tick as one builder raises a
    // new building. A building mended to full keeps its menders on as
    // workers, as a finished one does its builders.
    if !repairers.is_empty() {
        for (sim_entity, owner, building, pos, mut health, workplace) in damaged.iter_mut() {
            let count = repairers.get(&sim_entity.id).copied().unwrap_or(0);
            if count == 0 || health.is_full() {
                continue;
            }
            let Some(def) = game_data.building_defs.for_type(building.building_type) else {
                continue;
            };
            let bonus = modifiers.get(owner.player_id).build_speed_bonus.max(0) as u64;
            let per_builder =
                (u64::from(health.max) * (100 + bonus) / 100 / u64::from(def.build_ticks.max(1)))
                    .max(1);
            health.heal((per_builder * u64::from(count)).min(u64::from(u32::MAX)) as u32);
            if health.is_full() {
                finished.push((
                    sim_entity.id,
                    owner.player_id,
                    building.building_type,
                    (pos.x, pos.z),
                    workplace.cloned(),
                ));
                repaired.push(sim_entity.id);
            }
        }
    }
    if finished.is_empty() {
        return;
    }
    // Wall pieces still to be built, in id order: the builders of a piece
    // just finished go on to the nearest of their owner's.
    let mut walls_left: Vec<(EntityId, PlayerId, (f32, f32))> = sites
        .iter()
        .filter(|(_, sim, _, b, ..)| {
            b.building_type.is_wall() && !finished.iter().any(|f| f.0 == sim.id)
        })
        .map(|(_, sim, owner, _, pos, ..)| (sim.id, owner.player_id, (pos.x, pos.z)))
        .collect();
    walls_left.sort_by_key(|(id, ..)| *id);

    for (site, player, building_type, pos, workplace) in finished {
        let Some(def) = game_data.building_defs.for_type(building_type) else {
            continue;
        };
        let mended = repaired.contains(&site);
        if def.population > 0 && !mended {
            if let Some(state) = sim_world.get_player_mut(player) {
                state.population_cap += def.population;
            }
        }
        // A workplace's first load: some of its resource, up to storage.
        // Mending it gives none.
        if let Some(work) = def.work.filter(|work| work.on_completion > 0 && !mended) {
            if let Some(state) = sim_world.get_player_mut(player) {
                let mut bonus = ResourceBundle::default();
                bonus.set(work.resource, work.on_completion);
                state.gather(&bonus);
            }
        }
        // Builders become its workers if it has work slots; the rest go idle.
        // Its workers carry on; menders join them while slots are free.
        let busy: Vec<u32> = citizens
            .iter()
            .filter_map(|(_, task, ..)| match task.task {
                Task::Work { building, slot } if building == site => Some(slot),
                _ => None,
            })
            .collect();
        let mut crew: Vec<(EntityId, Mut<CitizenTask>, (f32, f32), bool)> = citizens
            .iter_mut()
            .filter(|(_, task, ..)| {
                task.task == Task::Build(site) || task.task == Task::Repair(site)
            })
            .map(|(entity, task, at, leaves)| (entity.id, task, (at.x, at.z), leaves))
            .collect();
        crew.sort_by_key(|(id, ..)| *id);
        if building_type.is_wall() {
            let next = walls_left
                .iter()
                .filter(|(_, owner, at)| {
                    *owner == player && shared::distance(pos.0, pos.1, at.0, at.1) <= WALL_HOP
                })
                .min_by(|a, b| {
                    let da = shared::distance(pos.0, pos.1, a.2 .0, a.2 .1);
                    let db = shared::distance(pos.0, pos.1, b.2 .0, b.2 .1);
                    da.total_cmp(&db).then(a.0.cmp(&b.0))
                })
                .copied();
            if let Some((next, _, at)) = next {
                for (_, mut task, from, _) in crew {
                    assign_build(&mut task, next, at, def.footprint, from);
                }
                continue;
            }
        }
        // Only a workplace for citizens takes its builders on (scholars
        // work in a university).
        let for_citizens = def.work.is_some_and(|w| w.workers == UnitType::Citizen);
        let slots = workplace
            .as_ref()
            .filter(|_| for_citizens)
            .map_or(0, |w| w.slots);
        let claims = workplace.as_ref().map_or(&[][..], |w| &w.nodes[..]);
        let mut free = (0..slots).filter(|slot| !busy.contains(slot));
        for (_, mut task, _, leaves) in crew {
            // One with orders waiting goes on to them, and leaves the place
            // to someone who stays.
            let slot = if leaves {
                slots
            } else {
                free.next().unwrap_or(slots)
            };
            if slot < slots {
                let (goal, facing) = work_spot(def, pos, slot, claims, &map);
                *task = CitizenTask {
                    task: Task::Work {
                        building: site,
                        slot,
                    },
                    goal,
                    facing,
                    arrived: false,
                };
            } else {
                *task = CitizenTask::idle();
            }
        }
    }
}

/// Send newly assigned citizens walking: anyone with a task, not arrived and
/// without a move target gets one toward their goal. Runs before
/// [`citizen_system`] notices blocked paths, after orders are given.
pub fn dispatch_citizens(
    mut commands: Commands,
    citizens: Query<(Entity, &CitizenTask, Option<&Combatant>), Changed<CitizenTask>>,
    ticks: bevy_ecs::system::SystemChangeTick,
    mut noticed: ResMut<crate::save::Noticed>,
) {
    // A task that changes after this waits for the next tick: a saved match
    // keeps which.
    noticed.tasks = Some(ticks.this_run());
    for (entity, task, combat) in citizens.iter() {
        // A citizen fighting is walked by `combat_system`.
        let fighting = combat.is_some_and(|c| c.target.is_some());
        if task.building().is_some() && !task.arrived && !fighting {
            commands
                .entity(entity)
                .insert(MoveTarget::new(task.goal.0, task.goal.1));
        }
    }
}

/// Workplaces whose workers each need a node of their own (lumber camps:
/// one woodcutter per tree) claim up to their data's slots of the free nodes
/// within their placement radius when they are laid, nearest first, and get
/// one slot per node. They claim only nodes a worker can stand right beside
/// and walk to, and keep where for [`work_spot`] (see
/// [`shared::claim_nodes`]). A node stays claimed while its workplace
/// stands. Several laid in one tick claim in id order.
pub fn claim_nodes_system(
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    mut workplaces: Query<(&SimEntity, &SimPosition, &Building, &mut Workplace)>,
    nodes: Query<(&SimEntity, &SimPosition, &ResourceNode)>,
) {
    if !workplaces.iter().any(|(.., w)| w.claim_pending) {
        return;
    }
    let mut claimed: BTreeSet<EntityId> = workplaces
        .iter()
        .flat_map(|(.., w)| w.nodes.iter().map(|claim| claim.node))
        .collect();
    // Every tree and peak: they all stand in a worker's way.
    let solids: Vec<(f32, f32, f32)> = nodes
        .iter()
        .filter(|(.., node)| node.resource_type.solid_half() > 0.0)
        .map(|(_, pos, node)| (pos.x, pos.z, node.resource_type.solid_half()))
        .collect();
    let mut pending: Vec<_> = workplaces
        .iter_mut()
        .filter(|(.., w)| w.claim_pending)
        .collect();
    pending.sort_by_key(|(sim, ..)| sim.id);
    for (_, pos, building, mut workplace) in pending {
        workplace.claim_pending = false;
        let Some(def) = game_data.building_defs.for_type(building.building_type) else {
            continue;
        };
        let radius = match def.placement {
            Placement::NearResource { radius, .. } => radius,
            Placement::Anywhere | Placement::Coast | Placement::OnDeposit { .. } => 0.0,
        };
        let max = def.work.map_or(0, |work| work.slots);
        let free = nodes
            .iter()
            .filter(|(sim, _, node)| {
                node.resource_type == workplace.resource && !claimed.contains(&sim.id)
            })
            .map(|(sim, node_pos, _)| (sim.id, node_pos.x, node_pos.z));
        let got = shared::claim_nodes(
            &map.0,
            (pos.x, pos.z),
            radius,
            max,
            free,
            workplace.resource.solid_half(),
            &solids,
            def.work.map_or(1, |work| work.workers_per_node),
        );
        claimed.extend(got.iter().map(|claim| claim.node));
        workplace.slots = NodeClaim::spots(&got).count() as u32;
        workplace.nodes = got;
    }
}

/// Working citizens (and scholars inside their university) produce their
/// workplace's resource, and fishing boats casting their nets catch food and
/// gold.
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn work_system(
    encounter: Option<Res<crate::conquest::encounter::Encounter>>,
    rules: Res<crate::CustomRules>,
    mut sim_world: ResMut<SimWorld>,
    tick: Res<TickScheduler>,
    modifiers: Res<PlayerModifiers>,
    game_data: Res<GameData>,
    territory: Res<TerritoryMap>,
    mut workplaces: Query<
        (&SimEntity, &Owner, &SimPosition, &mut Workplace),
        Without<UnderConstruction>,
    >,
    buildings: Query<(&Owner, &SimPosition, &Building), Without<UnderConstruction>>,
    citizens: Query<&CitizenTask>,
    (scholars, mut fishers): (
        Query<&Inside>,
        Query<(&SimEntity, &Owner, &Unit, &mut Fisher)>,
    ),
    // Land tiles each player holds, for taxation: worked out from the
    // borders and the map whenever the borders change, so not state.
    (map, mut land): (Res<WorldMap>, Local<BTreeMap<PlayerId, u32>>),
    // Merchants camped at rare resource sites.
    (mut merchants, rare_sites): (
        Query<(&SimEntity, &Owner, &mut Merchant)>,
        Res<crate::world::MapRares>,
    ),
) {
    let factor = rules.0.income_factor();
    if territory.is_changed() || map.is_changed() {
        *land = territory
            .0
            .tiles_held(|x, z| map.0.terrain(x, z) == shared::Terrain::Land);
    }
    let mut working: BTreeMap<EntityId, u32> = BTreeMap::new();
    for task in citizens.iter() {
        if let (Task::Work { building, .. }, true) = (task.task, task.arrived) {
            *working.entry(building).or_default() += 1;
        }
    }
    for inside in scholars.iter() {
        *working.entry(inside.0).or_default() += 1;
    }
    let boosts = city_boosts(&territory.0, &game_data, &modifiers, &buildings);

    // Storage, from finished buildings. Sums, so query order does not matter.
    let mut storage: BTreeMap<u8, shared::ResourceBundle> = BTreeMap::new();
    for (owner, _, building) in buildings.iter() {
        if let Some(def) = game_data.building_defs.for_type(building.building_type) {
            storage
                .entry(owner.player_id.0)
                .or_default()
                .add(&def.storage);
        }
    }
    // Plus what each player has researched.
    for &id in sim_world.players.keys() {
        let extra = modifiers.get(PlayerId(id)).storage_bonus;
        if extra > 0 {
            storage
                .entry(id)
                .or_default()
                .add(&shared::ResourceBundle::splat(extra));
        }
    }
    // Income in thousandths per tick, by player and resource.
    let mut income: BTreeMap<(u8, u8), u64> = BTreeMap::new();

    for (entity, owner, pos, mut workplace) in workplaces.iter_mut() {
        let resource = workplace.resource as u8;
        let in_city = territory
            .0
            .city_at(owner.player_id, pos.x, pos.z)
            .and_then(|city| boosts.city.get(&(city.id, resource)));
        let on_lands = territory
            .0
            .claim_holding(owner.player_id, pos.x, pos.z)
            .and_then(|claim| boosts.lands.get(&(claim.id, resource)));
        let city_boost = in_city
            .copied()
            .unwrap_or(0)
            .max(on_lands.copied().unwrap_or(0));
        if workplace.city_boost != city_boost {
            workplace.city_boost = city_boost;
        }
        let workers = working.get(&entity.id).copied().unwrap_or(0);
        if workers == 0 {
            continue;
        }
        let mods = modifiers.get(owner.player_id);
        let bonus = mods
            .gather_rate_bonus
            .get(&workplace.resource)
            .copied()
            .unwrap_or(0);
        let gained =
            factor * shared::workplace_output(workplace.milli_per_tick, workers, bonus, city_boost);
        *income
            .entry((owner.player_id.0, workplace.resource as u8))
            .or_default() += u64::from(gained);
        workplace.accumulator += mods.worker_output(gained, tick.tick());
        let whole = workplace.accumulator / 1000;
        workplace.accumulator %= 1000;
        if whole > 0 {
            if let Some(player) = sim_world.get_player_mut(owner.player_id) {
                player.storage = storage.get(&owner.player_id.0).copied().unwrap_or_default();
                let mut gathered = shared::ResourceBundle::ZERO;
                gathered.set(workplace.resource, whole);
                player.gather(&gathered);
            }
        }
    }

    // Fishing boats casting their nets, in id order.
    let ticks_per_minute = u64::from(tick.tick_rate.max(1)) * 60;
    let mut boats: Vec<_> = fishers
        .iter_mut()
        .filter(|(.., fisher)| fisher.casting)
        .collect();
    boats.sort_by_key(|(sim, ..)| sim.id);
    for (_, owner, unit, mut fisher) in boats {
        let Some(catch) = game_data
            .unit_defs
            .for_tier(unit.unit_type, unit.tier)
            .and_then(|def| def.fishing)
        else {
            continue;
        };
        // Research that makes workers of a resource produce more (Better
        // Tools) makes boats catch more of it too.
        let mods = modifiers.get(owner.player_id);
        let per_tick = |per_minute: u32, resource: ResourceType| {
            let bonus = mods
                .gather_rate_bonus
                .get(&resource)
                .copied()
                .unwrap_or(0)
                .max(-100);
            factor
                * (u64::from(per_minute) * 1000 * (100 + bonus) as u64 / 100 / ticks_per_minute)
                    as u32
        };
        let (food, gold) = (
            per_tick(catch.food_per_minute, ResourceType::Food),
            per_tick(catch.gold_per_minute, ResourceType::Gold),
        );
        let id = owner.player_id.0;
        *income.entry((id, ResourceType::Food as u8)).or_default() += u64::from(food);
        *income.entry((id, ResourceType::Gold as u8)).or_default() += u64::from(gold);
        fisher.food_milli += mods.worker_output(food, tick.tick());
        fisher.gold_milli += mods.worker_output(gold, tick.tick());
        let mut gathered = shared::ResourceBundle::ZERO;
        gathered.food = fisher.food_milli / 1000;
        gathered.gold = fisher.gold_milli / 1000;
        fisher.food_milli %= 1000;
        fisher.gold_milli %= 1000;
        if gathered.total() > 0 {
            if let Some(player) = sim_world.get_player_mut(owner.player_id) {
                player.storage = storage.get(&id).copied().unwrap_or_default();
                player.gather(&gathered);
            }
        }
    }

    // Merchants camped at rare resource sites, in id order: each brings in
    // its rare's resource, more on its owner's land (and more again with
    // their taxation).
    let mut camped: Vec<_> = merchants
        .iter_mut()
        .filter(|(.., merchant)| merchant.deployed)
        .collect();
    camped.sort_by_key(|(sim, ..)| sim.id);
    for (_, owner, mut merchant) in camped {
        let Some(site) = merchant.site.and_then(|id| rare_sites.get(id)) else {
            continue;
        };
        let Some(def) = game_data.rares.get(site.rare) else {
            continue;
        };
        let mods = modifiers.get(owner.player_id);
        let at_home =
            territory.0.owner_at(site.position[0], site.position[2]) == Some(owner.player_id);
        let bonus = mods
            .gather_rate_bonus
            .get(&def.resource)
            .copied()
            .unwrap_or(0);
        let percent = shared::merchant_percent(at_home, mods.tax_percent, bonus);
        let gained = factor
            * (u64::from(def.per_minute) * 1000 * u64::from(percent) / 100 / ticks_per_minute)
                as u32;
        let id = owner.player_id.0;
        *income.entry((id, def.resource as u8)).or_default() += u64::from(gained);
        merchant.milli += mods.worker_output(gained, tick.tick());
        let whole = merchant.milli / 1000;
        merchant.milli %= 1000;
        if whole > 0 {
            if let Some(player) = sim_world.get_player_mut(owner.player_id) {
                player.storage = storage.get(&id).copied().unwrap_or_default();
                let mut gathered = shared::ResourceBundle::ZERO;
                gathered.set(def.resource, whole);
                player.gather(&gathered);
            }
        }
    }

    // Tribute (a wonder's) and taxes (`shared::tax_per_minute` for the land
    // held): each tick pays what brings the minute's total to
    // `per_minute * t / ticks_per_minute`, so a minute pays exactly
    // `per_minute` with nothing carried between ticks.
    let now = tick.tick();
    for player in sim_world.players.values_mut() {
        let id = player.id.0;
        player.storage = storage.get(&id).copied().unwrap_or_default();
        let mods = modifiers.get(player.id);
        let mut tribute = mods.tribute;
        if let Some(supplies) = encounter
            .as_ref()
            .and_then(|battle| battle.supplies_for(player.id))
        {
            tribute.add(supplies);
        }
        if mods.tax_percent > 0 {
            let held = land.get(&player.id).copied().unwrap_or(0);
            tribute.gold += shared::tax_per_minute(held, mods.tax_percent);
        }
        let mut paid = shared::ResourceBundle::ZERO;
        for resource in shared::ResourceType::ALL {
            tribute.set(resource, tribute.get(resource) * factor);
            let rate = u64::from(tribute.get(resource));
            let due =
                rate * now / ticks_per_minute - rate * now.saturating_sub(1) / ticks_per_minute;
            paid.set(resource, due as u32);
        }
        if paid.total() > 0 {
            player.gather(&paid);
        }
        let mut per_minute = shared::ResourceBundle::ZERO;
        for resource in shared::ResourceType::ALL {
            let milli = income.get(&(id, resource as u8)).copied().unwrap_or(0);
            per_minute.set(
                resource,
                mods.worker_income(milli, ticks_per_minute) + tribute.get(resource),
            );
        }
        player.income = per_minute;
    }
}

/// The boosts cities give, each keyed by (town center id, resource): the
/// largest boost among its finished buildings, raised by what their owner
/// has researched. `city` reaches what stands in the city, `lands` (a
/// refinery's, [`shared::BoostDef::lands`]) everything its town center
/// holds.
#[derive(Default)]
struct CityBoosts {
    city: BTreeMap<(u64, u8), u32>,
    lands: BTreeMap<(u64, u8), u32>,
}

fn city_boosts(
    territory: &Territory,
    game_data: &GameData,
    modifiers: &PlayerModifiers,
    buildings: &Query<(&Owner, &SimPosition, &Building), Without<UnderConstruction>>,
) -> CityBoosts {
    let mut boosts = CityBoosts::default();
    for (owner, pos, building) in buildings.iter() {
        let Some(boost) = game_data
            .building_defs
            .for_type(building.building_type)
            .and_then(|def| def.boost)
        else {
            continue;
        };
        if let Some(city) = territory.city_at(owner.player_id, pos.x, pos.z) {
            let percent =
                boost.percent + modifiers.get(owner.player_id).boost_bonus(boost.resource);
            let map = if boost.lands {
                &mut boosts.lands
            } else {
                &mut boosts.city
            };
            let entry = map.entry((city.id, boost.resource as u8)).or_insert(0);
            *entry = (*entry).max(percent);
        }
    }
    boosts
}

/// Enemy units inside a player's borders lose health over time, except
/// those that are immune (scouts), those garrisoned in a building, and those
/// fighting someone within reach: an army besieging a city lives off the
/// land it is taking. Its opposite: a wounded unit inside its own borders
/// (sheltering in a building there too) slowly heals
/// ([`heal_per_second`]), unless it is fighting someone within reach.
#[allow(clippy::type_complexity)]
pub fn attrition_system(
    tick: Res<TickScheduler>,
    territory: Res<TerritoryMap>,
    modifiers: Res<PlayerModifiers>,
    mut units: Query<
        (
            &Owner,
            &SimPosition,
            &mut Health,
            Option<&Combatant>,
            Has<AttritionImmune>,
            Has<Inside>,
        ),
        // Nobody's land wears down, or heals, what flies over it.
        (With<Unit>, Without<Airborne>),
    >,
) {
    if tick.tick() % u64::from(tick.tick_rate.max(1)) != 0 {
        return;
    }
    for (owner, pos, mut health, fighter, immune, inside) in units.iter_mut() {
        if fighter.is_some_and(|f| f.in_range) {
            continue;
        }
        match territory.0.owner_at(pos.x, pos.z) {
            Some(land) if land == owner.player_id => {
                if !health.is_full() && !health.is_dead() {
                    // Versailles adds to it.
                    let amount = heal_per_second(health.max) + modifiers.get(land).healing;
                    health.heal(amount);
                }
            }
            // The land's owner may make it worse (the Great Wall); the Statue
            // of Liberty spares its holder's units.
            Some(land) if !immune && !inside && !modifiers.get(owner.player_id).no_attrition => {
                health.damage(ATTRITION_PER_SECOND + modifiers.get(land).attrition_bonus)
            }
            _ => {}
        }
    }
}

/// Take a unit of `player`'s out of the world (dead, or deleted by its
/// owner), and its place out of their population.
pub(crate) fn remove_unit(
    commands: &mut Commands,
    sim_world: &mut SimWorld,
    game_data: &GameData,
    (id, entity): (EntityId, Entity),
    player: PlayerId,
    unit_type: UnitType,
) {
    commands.entity(entity).despawn();
    sim_world.unregister_entity(id);
    let population = game_data
        .unit_defs
        .for_type(unit_type)
        .map_or(1, |def| def.population);
    if let Some(state) = sim_world.get_player_mut(player) {
        state.population = state.population.saturating_sub(population);
    }
}

/// Remove units and buildings that have run out of health. A building's
/// queue is lost (its units were never made, so their prices come down
/// again), and anyone working inside it dies with it; a garrison is put
/// outside it instead, alive. A finished town center is never destroyed: it
/// is captured (`capture_system`). The player whose blow brought a building
/// down (`LastHit`) takes its loot (`shared::loot`), in id order, through
/// `PlayerState::gather`, so their storage caps it.
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn death_system(
    mut commands: Commands,
    mut sim_world: ResMut<SimWorld>,
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    obstacles: Res<crate::systems::Obstacles>,
    units: Query<(Entity, &SimEntity, &Owner, &Unit, &Health, Option<&Inside>)>,
    buildings: Query<
        (
            Entity,
            &SimEntity,
            &Owner,
            &Building,
            &Health,
            Option<&ProductionQueue>,
            Option<&UnderConstruction>,
            Has<Wonder>,
            Option<&LastHit>,
        ),
        Without<Unit>,
    >,
    buildings_at: Query<(&SimPosition, &Building)>,
) {
    let mut fallen: Vec<(
        EntityId,
        Entity,
        PlayerId,
        BuildingType,
        bool,
        Vec<QueueKind>,
        Option<(PlayerId, ResourceBundle)>,
    )> = buildings
        .iter()
        // A finished town center is captured instead (`capture_system`), and
        // a finished wonder can't fall at all.
        .filter(|(_, _, _, building, health, _, site, wonder, _)| {
            health.is_dead()
                && (site.is_some()
                    || (building.building_type != BuildingType::TownCenter && !*wonder))
        })
        .map(
            |(entity, sim_entity, owner, building, _, queue, site, _, last_hit)| {
                let queued = queue
                    .map(|q| q.items.iter().map(|item| item.kind.clone()).collect())
                    .unwrap_or_default();
                let loot = last_hit
                    .filter(|hit| hit.0 != owner.player_id)
                    .zip(game_data.building_defs.for_type(building.building_type))
                    .map(|(hit, def)| {
                        let built = site.map(|site| (site.progress, site.total));
                        (hit.0, shared::loot(&def.cost, built))
                    });
                (
                    sim_entity.id,
                    entity,
                    owner.player_id,
                    building.building_type,
                    site.is_none(),
                    queued,
                    loot,
                )
            },
        )
        .collect();
    fallen.sort_by_key(|(id, ..)| *id);
    let gone: BTreeSet<EntityId> = fallen.iter().map(|(id, ..)| *id).collect();
    // Fallen buildings that held a garrison, and where they stood.
    let strongholds: BTreeMap<EntityId, ((f32, f32), u32)> = fallen
        .iter()
        .filter(|(.., building_type, _, _, _)| {
            game_data
                .building_defs
                .for_type(*building_type)
                .is_some_and(|def| def.garrison.is_some())
        })
        .filter_map(|(id, entity, ..)| {
            let (pos, building) = buildings_at.get(*entity).ok()?;
            Some((*id, ((pos.x, pos.z), building.footprint)))
        })
        .collect();
    // Their garrisons come out, alive, in id order.
    let mut freed: BTreeMap<EntityId, Vec<(EntityId, Entity)>> = BTreeMap::new();
    for (entity, sim_entity, _, _, health, inside) in units.iter() {
        if let Some(inside) = inside.filter(|i| strongholds.contains_key(&i.0)) {
            if !health.is_dead() {
                freed
                    .entry(inside.0)
                    .or_default()
                    .push((sim_entity.id, entity));
            }
        }
    }
    for (building, mut within) in freed {
        let Some(&(at, footprint)) = strongholds.get(&building) else {
            continue;
        };
        within.sort_by_key(|(id, _)| *id);
        let spots = crate::systems::garrison_exits(&map.0, &obstacles, at, footprint, within.len());
        for ((_, entity), (x, z)) in within.into_iter().zip(spots) {
            commands
                .entity(entity)
                .remove::<Inside>()
                .insert(SimPosition::new(x, z));
        }
    }

    // Anyone inside a holder that is gone, other than a garrison let out
    // above, dies with it.
    let lost = |holder: EntityId| {
        (gone.contains(&holder) && !strongholds.contains_key(&holder))
            || sim_world.get_bevy_entity(holder).is_none()
    };
    let mut dead: Vec<(EntityId, Entity, PlayerId, UnitType)> = units
        .iter()
        .filter(|(_, _, _, unit, health, inside)| {
            // The bell puts citizens outside even if the city is gone.
            health.is_dead()
                || (unit.unit_type != UnitType::Citizen && inside.is_some_and(|i| lost(i.0)))
        })
        .map(|(entity, sim_entity, owner, unit, ..)| {
            (sim_entity.id, entity, owner.player_id, unit.unit_type)
        })
        .collect();
    dead.sort_by_key(|(id, ..)| *id);
    for (id, entity, player, unit_type) in dead {
        remove_unit(
            &mut commands,
            &mut sim_world,
            &game_data,
            (id, entity),
            player,
            unit_type,
        );
    }

    for (id, entity, player, building_type, finished, queued, loot) in fallen {
        if let Some((looter, loot)) = loot {
            if let Some(state) = sim_world.get_player_mut(looter) {
                let before = state.resources;
                state.gather(&loot);
                for resource in ResourceType::ALL {
                    let rise = state
                        .resources
                        .get(resource)
                        .saturating_sub(before.get(resource));
                    let total = state.looted.get(resource).saturating_add(rise);
                    state.looted.set(resource, total);
                }
            }
        }
        commands.entity(entity).despawn();
        sim_world.unregister_entity(id);
        let population = game_data
            .building_defs
            .for_type(building_type)
            .map_or(0, |def| def.population);
        if let Some(state) = sim_world.get_player_mut(player) {
            if finished {
                state.population_cap = state.population_cap.saturating_sub(population);
            }
            for kind in queued {
                if let QueueKind::Unit(unit) = kind {
                    if let Some(count) = state.ordered.get_mut(&unit) {
                        *count = count.saturating_sub(1);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builders_stand_on_the_site_edge() {
        assert_eq!(build_spot((10.0, 10.0), 2, (0.0, 10.0)), (9.15, 10.0));
        assert_eq!(build_spot((10.0, 10.0), 2, (10.2, 10.3)), (10.2, 10.3));
    }

    #[test]
    fn slots_fill_in_order() {
        let mut tasks = vec![CitizenTask::idle(); 2];
        tasks[0].task = Task::Work {
            building: EntityId::new(7),
            slot: 0,
        };
        let used = occupied_slots(tasks.iter());
        assert_eq!(free_slot(used.get(&EntityId::new(7)), 3), Some(1));
        assert_eq!(free_slot(used.get(&EntityId::new(8)), 3), Some(0));
        assert_eq!(free_slot(Some(&vec![0, 1]), 2), None);
    }
}

/// Send units trained at a building with a rally point on their way: to the
/// ground spot, or to the rally building, where citizens take a free work
/// slot (or help build it) and anyone else waits in front of it.
#[allow(clippy::type_complexity)]
pub fn rally_system(
    mut commands: Commands,
    sim_world: Res<SimWorld>,
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    mut rallying: Query<(
        Entity,
        &SimEntity,
        &Owner,
        &SimPosition,
        &Rallying,
        Option<&mut CitizenTask>,
        Option<&Mobility>,
    )>,
    others: Query<&CitizenTask, Without<Rallying>>,
    buildings: Query<(
        &Owner,
        &SimPosition,
        &Building,
        Has<UnderConstruction>,
        Option<&Workplace>,
    )>,
) {
    if rallying.is_empty() {
        return;
    }
    let mut used = occupied_slots(others.iter());
    // Oldest first, so slots go the same way every run.
    let mut order: Vec<(EntityId, Entity)> = rallying
        .iter()
        .map(|(entity, sim_entity, ..)| (sim_entity.id, entity))
        .collect();
    order.sort_by_key(|(id, _)| *id);

    for (_, entity) in order {
        let Ok((_, _, owner, at, rallying, task, mobility)) = rallying.get_mut(entity) else {
            continue;
        };
        let rally = rallying.0;
        let at = (at.x, at.z);
        commands.entity(entity).remove::<Rallying>();
        let target = match rally {
            RallyPoint::Ground { x, z } => {
                commands.entity(entity).insert(MoveTarget::new(x, z));
                continue;
            }
            RallyPoint::Building(id) => id,
        };
        let Some((pos, building, site, workplace)) = sim_world
            .get_bevy_entity(target)
            .and_then(|e| buildings.get(e).ok())
            .filter(|(o, ..)| o.player_id == owner.player_id)
            .map(|(_, pos, building, site, workplace)| ((pos.x, pos.z), building, site, workplace))
        else {
            continue; // the rally building is gone: stay put
        };
        let Some(def) = game_data.building_defs.for_type(building.building_type) else {
            continue;
        };
        if let Some(mut task) = task {
            if site {
                assign_build(&mut task, target, pos, def.footprint, at);
                continue;
            }
            let for_citizens = def.work.is_some_and(|w| w.workers == UnitType::Citizen);
            if let Some(workplace) = workplace.filter(|_| for_citizens) {
                if let Some(slot) = free_slot(used.get(&target), workplace.slots) {
                    used.entry(target).or_default().push(slot);
                    let (goal, facing) = work_spot(def, pos, slot, &workplace.nodes, &map);
                    *task = CitizenTask {
                        task: Task::Work {
                            building: target,
                            slot,
                        },
                        goal,
                        facing,
                        arrived: false,
                    };
                    continue;
                }
            }
        }
        // No job there: wait just in front of it, on dry land (a ship, on
        // the water).
        let reach = def.footprint as f32 / 2.0 + 0.8;
        let domain = match mobility.map(|m| m.0) {
            Some(Domain::Sea) => Domain::Sea,
            _ => Domain::Land,
        };
        let (x, z) = map
            .0
            .nearest_for(domain, pos.0 - reach, pos.1 - reach, 4)
            .unwrap_or(at);
        commands.entity(entity).insert(MoveTarget::new(x, z));
    }
}

/// Seconds a citizen stands idle before it goes to work by itself.
pub const FIND_WORK_AFTER_SECONDS: u32 = 15;

/// Somewhere a citizen could go to work: a site under construction, or a
/// finished workplace for citizens.
struct Opening<'a> {
    id: EntityId,
    owner: PlayerId,
    pos: (f32, f32),
    def: &'a BuildingDef,
    /// The workplace, for a finished one (`None`: a site to build).
    workplace: Option<&'a Workplace>,
}

/// Citizens who have stood idle for [`FIND_WORK_AFTER_SECONDS`] go to work
/// at the nearest of their owner's buildings that can use them: a site under
/// construction, or a farm, lumber camp or mine with a free place. If there
/// is none, they look again every second. A citizen that can't cross water
/// only looks on its own stretch of land.
#[allow(clippy::type_complexity)]
pub fn find_work_system(
    sim_world: Res<SimWorld>,
    tick: Res<TickScheduler>,
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    // Derived from the map alone, so not part of the state.
    mut regions: Local<Option<(u64, LandRegions)>>,
    // Not those inside a building.
    mut citizens: Query<
        (
            &SimEntity,
            &Owner,
            &SimPosition,
            &mut CitizenTask,
            &mut IdleTicks,
            Option<&Mobility>,
            Has<MoveTarget>,
            Option<&Combatant>,
        ),
        Without<Inside>,
    >,
    buildings: Query<(
        &SimEntity,
        &Owner,
        &Building,
        &SimPosition,
        Has<UnderConstruction>,
        Option<&Workplace>,
    )>,
) {
    let rate = tick.tick_rate.max(1);
    let after = FIND_WORK_AFTER_SECONDS * rate;
    let mut due: Vec<(EntityId, PlayerId, (f32, f32), Domain)> = Vec::new();
    for (sim_entity, owner, pos, task, mut idle, mobility, moving, combat) in citizens.iter_mut() {
        let fighting = combat.is_some_and(|c| c.engaged());
        let standing = task.task == Task::Idle && !moving && !fighting;
        let ticks = if standing {
            idle.0.saturating_add(1)
        } else {
            0
        };
        if idle.0 != ticks {
            idle.0 = ticks;
        }
        // Once it has stood idle long enough, then once a second.
        if ticks >= after && (ticks - after) % rate == 0 {
            let domain = mobility.map_or(Domain::Land, |m| m.0);
            due.push((sim_entity.id, owner.player_id, (pos.x, pos.z), domain));
        }
    }
    if due.is_empty() {
        return;
    }
    due.sort_by_key(|(id, ..)| *id);

    let digest = map.0.digest();
    if regions.as_ref().is_none_or(|(d, _)| *d != digest) {
        *regions = Some((digest, map.0.land_regions()));
    }
    let Some((_, regions)) = regions.as_ref() else {
        return;
    };
    let mut openings: Vec<Opening> = buildings
        .iter()
        .filter_map(|(sim_entity, owner, building, pos, site, workplace)| {
            let def = game_data.building_defs.for_type(building.building_type)?;
            let workplace = if site {
                None
            } else {
                // Only workplaces for citizens (not a university).
                Some(
                    workplace
                        .filter(|_| def.work.is_some_and(|w| w.workers == UnitType::Citizen))?,
                )
            };
            Some(Opening {
                id: sim_entity.id,
                owner: owner.player_id,
                pos: (pos.x, pos.z),
                def,
                workplace,
            })
        })
        .collect();
    openings.sort_by_key(|opening| opening.id);
    let mut used = occupied_slots(citizens.iter().map(|(_, _, _, task, ..)| task));
    // Builders bound for each site, so none goes to one that has as many as
    // it takes (a wonder's crew).
    let mut crews: BTreeMap<EntityId, u32> = BTreeMap::new();
    for (_, _, _, task, ..) in citizens.iter() {
        if let Task::Build(site) = task.task {
            *crews.entry(site).or_default() += 1;
        }
    }

    for (id, player, at, domain) in due {
        // Without a way across water, only buildings on the same land.
        let home = match domain {
            Domain::Land => regions.at(at.0, at.1),
            Domain::Amphibious | Domain::Sea | Domain::Air => None,
        };
        let nearest = openings
            .iter()
            .filter(|o| o.owner == player)
            .filter(|o| home.is_none_or(|home| regions.at(o.pos.0, o.pos.1) == Some(home)))
            .filter_map(|o| {
                let slot = match o.workplace {
                    None => {
                        let crew = crews.get(&o.id).copied().unwrap_or(0);
                        if o.def.max_builders.is_some_and(|most| crew >= most) {
                            return None;
                        }
                        None
                    }
                    Some(workplace) => Some(free_slot(used.get(&o.id), workplace.slots)?),
                };
                Some((shared::distance(at.0, at.1, o.pos.0, o.pos.1), o, slot))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        let Some((_, opening, slot)) = nearest else {
            continue;
        };
        let Some(Ok((.., mut task, mut idle, _, _, _))) = sim_world
            .get_bevy_entity(id)
            .map(|entity| citizens.get_mut(entity))
        else {
            continue;
        };
        idle.0 = 0;
        match (opening.workplace, slot) {
            (Some(workplace), Some(slot)) => {
                used.entry(opening.id).or_default().push(slot);
                let (goal, facing) =
                    work_spot(opening.def, opening.pos, slot, &workplace.nodes, &map);
                *task = CitizenTask {
                    task: Task::Work {
                        building: opening.id,
                        slot,
                    },
                    goal,
                    facing,
                    arrived: false,
                };
            }
            _ => {
                *crews.entry(opening.id).or_default() += 1;
                assign_build(
                    &mut task,
                    opening.id,
                    opening.pos,
                    opening.def.footprint,
                    at,
                );
            }
        }
    }
}
