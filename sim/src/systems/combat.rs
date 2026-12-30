//! Combat, capture and the end of the match.
//!
//! - [`combat_system`]: every unit that can fight picks its target (the one
//!   it was ordered to attack, an enemy that comes within sight of a
//!   soldier standing idle, attack-moving or on patrol, or whoever just hit
//!   it), walks into reach and strikes on its cooldown. How far a soldier
//!   goes after an enemy it took on by itself is its [`Stance`]: as far as
//!   it takes (aggressive), [`LEASH`] from where it stood and then back
//!   (defensive, the usual one), or not a step (hold ground: only what is
//!   within its reach). Missiles always hit, at once:
//!   the client draws the arrow. Only ships fight on the water: anyone else
//!   rows across it (a land unit whose owner has a dockyard) but strikes only
//!   standing on land, comes ashore to fight, and takes on nothing out on
//!   the water that it can't hit from where it stands ashore. Then every finished building that shoots
//!   (a castle or a fitted gate, [`Tower`]) looses a volley at the nearest
//!   enemy unit in reach, an arrow more for each soldier garrisoned inside
//!   it.
//! - [`capture_system`]: a finished town center brought to nothing changes
//!   hands, with every building of its old owner on its land, and
//!   assimilates for [`ASSIMILATION_SECONDS`]. Anything else at nothing is
//!   destroyed by `death_system`.
//! - [`victory_system`]: counts assimilation down; when a captured city
//!   has settled, works out who is out of the match by the match's
//!   [`VictoryCondition`]; keeps everyone's share of the land, and in a
//!   Territory or Classic match the countdown of whoever holds enough of
//!   what is settled. In Classic, land and wonder leads each have a clock
//!   that pauses when lost. The last player standing wins in any match.
//!
//! Everything here goes through units and buildings in id order, and keeps
//! its own state on components that the state hash covers.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use shared::{
    BuildingAttack, BuildingType, Domain, EntityId, GameMap, HoldClock, LandRegions, PlayerId,
    PlayerStatus, Stance, UnitType, VictoryCondition, CLASSIC_HOLD_SECONDS, CLASSIC_WONDER_LEAD,
    TERRITORY_CITIES, TERRITORY_EARLIEST_SECONDS, TERRITORY_HOLD_SECONDS, TERRITORY_WIN_PERMILLE,
    WONDERS_TO_WIN,
};

use crate::components::*;
use crate::conquest::encounter::{Encounter, Objective};
use crate::data::{GameData, PlayerModifiers, UnitDef};
use crate::systems::{cell_of, clear_line, garrison_exits, Obstacles, TerritoryMap, Walker};
use crate::world::{SimWorld, Victory, WorldMap};
use crate::TickScheduler;

/// Grid buckets for finding who is near whom, in tiles.
const BUCKET: f32 = 8.0;
/// How much further a building's centre can be than its edge: half the
/// widest footprint ([`shared::MAX_FOOTPRINT`], 6 tiles, a wonder's
/// foundation) out to a corner, plus a unit's room.
const WIDEST: f32 = 4.6;
/// How much room a unit takes, in tiles from its centre.
const UNIT_RADIUS: f32 = 0.3;
/// A soldier standing idle looks for enemies every this many ticks (each
/// on its own tick, by id).
const SCAN_EVERY: u64 = 5;
/// A unit that took on an enemy by itself gives up once the chase has drawn
/// it this far from where it stood, in tiles (a soldier only while its
/// stance is defensive).
pub const LEASH: f32 = 12.0;
/// The same for a citizen, who has work to go back to.
pub const CITIZEN_LEASH: f32 = 6.0;
/// A chase that lost its way gives up unless it was this close to where
/// it was making for.
const CHASE_SLACK: f32 = 1.5;
/// Whoever has taken on a building by itself turns on enemy soldiers who come
/// this near, in tiles, or within its reach.
pub const TURNS_ON: f32 = 6.0;
/// Whoever keeps its distance ([`UnitDef::skirmishes`]) rides off while it
/// loads once somebody who would strike it is this near, in tiles.
/// Leave enough time to swing around the neighbours in a firing line.
const TOO_NEAR: f32 = 4.0;
/// How far it rides at a time, in tiles, and how long before it can shoot
/// again it turns round, in ticks. This and [`TOO_NEAR`] are what lets infantry
/// land a blow now and then: with less nobody on foot ever does, with twice as
/// much they always catch it (`tests/counters.rs` stages both).
const RIDES_OFF: f32 = 5.0;
const TURNS_ROUND: u32 = 6;
/// The ways it may ride, as cosine and sine of the angle to straight away
/// from them, best first. The first is a little to one side, so that it rides
/// round and not off the map; the last two go past them.
const WAYS_OFF: [(f32, f32); 7] = [
    (0.94, 0.34),
    (0.94, -0.34),
    (0.64, 0.77),
    (0.64, -0.77),
    (0.17, 0.98),
    (0.17, -0.98),
    (-0.34, 0.94),
];
/// A patrol's two ends are at least this far apart, in tiles: a shorter one
/// is no patrol, and one whose ends come this close (it could get no
/// further) is over.
pub const PATROL_MIN: f32 = 1.0;

/// Something that can be attacked, as the combat system sees it this tick.
#[derive(Clone, Copy, Debug)]
struct Mark {
    id: EntityId,
    entity: Entity,
    owner: PlayerId,
    x: f32,
    z: f32,
    /// From its centre to its edge, in tiles.
    radius: f32,
    kind: MarkKind,
    tier: u8,
    /// Taken off every blow it suffers: its tier's, for a unit.
    armor: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkKind {
    Unit(UnitType),
    Building(BuildingType),
}

/// Everyone who can be attacked, in id order, with a grid to find them by.
struct Field {
    marks: Vec<Mark>,
    /// The buckets anyone is in, from the first to the last on either axis.
    lo: (i32, i32),
    hi: (i32, i32),
    /// Who is in each, as places in `marks`: bucket after bucket, x first,
    /// and in id order within one. `starts` says where each begins, and at
    /// its end where the last one stops.
    inside: Vec<u32>,
    starts: Vec<u32>,
}

impl Field {
    fn new(mut marks: Vec<Mark>) -> Self {
        marks.sort_unstable_by_key(|mark| mark.id);
        let buckets = || marks.iter().map(|mark| bucket(mark.x, mark.z));
        let (mut lo, mut hi) = ((0, 0), (0, 0));
        for (n, (x, z)) in buckets().enumerate() {
            if n == 0 {
                (lo, hi) = ((x, z), (x, z));
            }
            lo = (lo.0.min(x), lo.1.min(z));
            hi = (hi.0.max(x), hi.1.max(z));
        }
        let deep = (hi.1 - lo.1 + 1) as usize;
        let at = |(x, z): (i32, i32)| (x - lo.0) as usize * deep + (z - lo.1) as usize;
        // How many there are in each bucket, and from that where each begins.
        let mut starts = vec![0; (hi.0 - lo.0 + 1) as usize * deep + 1];
        for bucket in buckets() {
            starts[at(bucket) + 1] += 1;
        }
        for bucket in 1..starts.len() {
            starts[bucket] += starts[bucket - 1];
        }
        let mut next = starts.clone();
        let mut inside = vec![0; marks.len()];
        for (index, bucket) in buckets().enumerate() {
            let next = &mut next[at(bucket)];
            inside[*next as usize] = index as u32;
            *next += 1;
        }
        Self {
            marks,
            lo,
            hi,
            inside,
            starts,
        }
    }

    /// Everyone in the buckets within `span` of (x, z), as places in
    /// `marks`: bucket after bucket, and in id order within one.
    fn around(&self, (x, z): (f32, f32), span: f32) -> impl Iterator<Item = usize> + '_ {
        let (from, to) = (bucket(x - span, z - span), bucket(x + span, z + span));
        let (z0, z1) = (from.1.max(self.lo.1), to.1.min(self.hi.1));
        let deep = (self.hi.1 - self.lo.1 + 1) as usize;
        (from.0.max(self.lo.0)..=to.0.min(self.hi.0))
            .filter(move |_| z0 <= z1)
            .flat_map(move |x| {
                // Buckets next to each other in z lie next to each other.
                let row = (x - self.lo.0) as usize * deep;
                let first = self.starts[row + (z0 - self.lo.1) as usize];
                let last = self.starts[row + (z1 - self.lo.1) as usize + 1];
                &self.inside[first as usize..last as usize]
            })
            .map(|&index| index as usize)
    }

    /// Who has this id, if they can still be attacked.
    fn find(&self, id: EntityId) -> Option<usize> {
        self.marks.binary_search_by_key(&id, |mark| mark.id).ok()
    }

    /// The enemy of `player` with this id, if it is still there.
    fn enemy(&self, id: EntityId, player: PlayerId) -> Option<usize> {
        self.find(id)
            .filter(|&index| self.marks[index].owner != player)
    }

    /// The nearest enemy of `player` whose edge is within `reach` of
    /// (x, z) and that `wanted` accepts: nearest edge first, then lowest id.
    fn nearest(
        &self,
        player: PlayerId,
        (x, z): (f32, f32),
        reach: f32,
        wanted: impl Fn(&Mark) -> bool,
    ) -> Option<usize> {
        let mut best: Option<(f32, EntityId, usize)> = None;
        for index in self.around((x, z), reach + WIDEST) {
            let mark = &self.marks[index];
            if mark.owner == player {
                continue;
            }
            let edge = edge_distance((x, z), mark);
            if edge > reach {
                continue;
            }
            let better = best.is_none_or(|(d, id, _)| {
                edge.total_cmp(&d).then(mark.id.cmp(&id)) == std::cmp::Ordering::Less
            });
            // Asked last: it can take some looking.
            if better && wanted(mark) {
                best = Some((edge, mark.id, index));
            }
        }
        best.map(|(.., index)| index)
    }

    /// Which way from `here` leads away from the enemies of `player` within
    /// `reach` that are `wanted`, the nearer ones counting for more: one tile
    /// of it. `None` if there are none, or they are all round.
    fn away_from(
        &self,
        player: PlayerId,
        here: (f32, f32),
        reach: f32,
        wanted: impl Fn(&Mark) -> bool,
    ) -> Option<(f32, f32)> {
        let mut away = (0.0, 0.0);
        for index in self.around(here, reach + UNIT_RADIUS) {
            let mark = &self.marks[index];
            if mark.owner == player || edge_distance(here, mark) > reach || !wanted(mark) {
                continue;
            }
            let (dx, dz) = (here.0 - mark.x, here.1 - mark.z);
            let square = (dx * dx + dz * dz).max(0.01);
            away = (away.0 + dx / square, away.1 + dz / square);
        }
        let far = (away.0 * away.0 + away.1 * away.1).sqrt();
        (far > 0.01).then(|| (away.0 / far, away.1 / far))
    }

    /// The nearest enemy of `player` within `reach` of the walls of a
    /// building centred on `at`, `half` tiles each way, that `wanted`
    /// accepts: nearest first, then lowest id.
    fn nearest_to_walls(
        &self,
        player: PlayerId,
        at: (f32, f32),
        half: f32,
        reach: f32,
        wanted: impl Fn(&Mark) -> bool,
    ) -> Option<usize> {
        let mut best: Option<(f32, EntityId, usize)> = None;
        for index in self.around(at, reach + half + WIDEST) {
            let mark = &self.marks[index];
            if mark.owner == player || !wanted(mark) {
                continue;
            }
            let gap = from_walls(at, half, mark);
            let better = best.is_none_or(|(d, id, _)| {
                gap.total_cmp(&d).then(mark.id.cmp(&id)) == std::cmp::Ordering::Less
            });
            if better {
                best = Some((gap, mark.id, index));
            }
        }
        best.map(|(.., index)| index)
    }

    /// Whether a wall shuts `to` off from a unit of `player`'s at `from`: a
    /// piece of wall, or a gate that isn't theirs, stands on the straight
    /// line between them. Houses and trees it can walk round.
    fn walled_off(
        &self,
        obstacles: &Obstacles,
        player: PlayerId,
        from: (f32, f32),
        to: (f32, f32),
    ) -> bool {
        // Two looks to a cell, so none the line crosses is stepped over.
        let looks = (shared::distance(from.0, from.1, to.0, to.1) * 4.0).ceil() as u32;
        (1..looks).any(|look| {
            let t = look as f32 / looks as f32;
            let (x, z) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            obstacles.building_at(cell_of(x, z)).is_some_and(|id| {
                !obstacles.opens_for(id, Some(player))
                    && self.find(id).is_some_and(|index| {
                        matches!(self.marks[index].kind, MarkKind::Building(kind) if kind.is_wall())
                    })
            })
        })
    }
}

fn bucket(x: f32, z: f32) -> (i32, i32) {
    ((x / BUCKET).floor() as i32, (z / BUCKET).floor() as i32)
}

/// From a unit at `at` to the edge of `mark`, less the unit's own room. A
/// building's edge is its square footprint, not a circle round it, or a
/// unit standing at a corner would never be close enough.
fn edge_distance(at: (f32, f32), mark: &Mark) -> f32 {
    let gap = match mark.kind {
        MarkKind::Unit(_) => shared::distance(at.0, at.1, mark.x, mark.z) - mark.radius,
        MarkKind::Building(_) => {
            let dx = ((at.0 - mark.x).abs() - mark.radius).max(0.0);
            let dz = ((at.1 - mark.z).abs() - mark.radius).max(0.0);
            (dx * dx + dz * dz).sqrt()
        }
    };
    (gap - UNIT_RADIUS).max(0.0)
}

/// Where a unit at `at` heads to catch `mark`: the mark itself, or for a
/// building the nearest point of its edge (pathfinding moves a goal inside
/// a building to the nearest free spot).
fn chase_goal(at: (f32, f32), mark: &Mark) -> (f32, f32) {
    match mark.kind {
        MarkKind::Unit(_) => (mark.x, mark.z),
        MarkKind::Building(_) => {
            let h = mark.radius;
            (
                at.0.clamp(mark.x - h, mark.x + h),
                at.1.clamp(mark.z - h, mark.z + h),
            )
        }
    }
}

/// Where a unit afloat at `at` comes ashore to fight `mark`: the middle of
/// the land tile nearest it, clear of buildings, trees and peaks, from which
/// `mark` is within `range`. `None` if no such tile is near the mark.
fn landing(
    map: &GameMap,
    obstacles: &Obstacles,
    at: (f32, f32),
    mark: &Mark,
    range: f32,
) -> Option<(f32, f32)> {
    let reach = (range + mark.radius + UNIT_RADIUS).ceil() as i32 + 1;
    let (cx, cz) = (mark.x.round() as i32, mark.z.round() as i32);
    let mut best: Option<(f32, (i32, i32))> = None;
    for tz in cz - reach..=cz + reach {
        for tx in cx - reach..=cx + reach {
            let (x, z) = (tx as f32, tz as f32);
            if !map.is_land(x, z)
                || obstacles.building_at(cell_of(x, z)).is_some()
                || edge_distance((x, z), mark) > range
            {
                continue;
            }
            let d = (x - at.0) * (x - at.0) + (z - at.1) * (z - at.1);
            // Ties keep the first in row order.
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, (tx, tz)));
            }
        }
    }
    best.map(|(_, (tx, tz))| (tx as f32, tz as f32))
}

/// A blow about to land.
struct Hit {
    victim: usize,
    damage: u32,
    by_player: PlayerId,
    by_unit: EntityId,
}

type Fighters<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Unit,
        &'static mut CombatStats,
        &'static mut Combatant,
        (Option<&'static MoveTarget>, Has<Unreached>),
        Option<&'static mut CitizenTask>,
        Option<&'static Mobility>,
        Option<&'static mut Velocity>,
    ),
    Without<Inside>,
>;

type Towers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Building,
        &'static mut Tower,
    ),
    (Without<UnderConstruction>, Without<Assimilating>),
>;

/// Finished, settled buildings that arm their city (temples).
type Temples<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Building,
    ),
    (
        With<ArmsCity>,
        Without<UnderConstruction>,
        Without<Assimilating>,
    ),
>;

type Targets<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        Option<&'static Unit>,
        Option<&'static Building>,
        (Has<Wonder>, Has<UnderConstruction>),
    ),
    // Aircraft in flight are out of reach of all of this (`air`).
    (With<Health>, Without<Inside>, Without<Airborne>),
>;

/// Pick targets, chase them and strike. See the module docs.
#[allow(clippy::too_many_arguments)]
pub fn combat_system(
    mut commands: Commands,
    tick: Res<TickScheduler>,
    game_data: Res<GameData>,
    mut sim_world: ResMut<SimWorld>,
    modifiers: Res<PlayerModifiers>,
    map: Res<WorldMap>,
    obstacles: Res<Obstacles>,
    targets: Targets,
    mut fighters: Fighters,
    mut health: Query<&mut Health>,
    (mut towers, garrisons): (Towers, Query<&Inside, With<Unit>>),
    (territory, temples): (Res<TerritoryMap>, Temples),
    // Derived from the map alone, so not part of the state.
    mut regions: Local<Option<LandRegions>>,
) {
    if regions.is_none() || map.is_changed() {
        *regions = Some(map.0.land_regions());
    }
    let regions = regions.as_ref().expect("worked out above");
    // Each player's armour bonus for a unit type, worked out once a tick.
    let mut armor_bonus: BTreeMap<(PlayerId, UnitType), u32> = BTreeMap::new();
    // A bell gives the city one point of armour once somebody reaches
    // it. The same counts decide the size of a castle's volley.
    let mut inside: BTreeMap<EntityId, u32> = BTreeMap::new();
    for within in garrisons.iter() {
        *inside.entry(within.0).or_default() += 1;
    }
    let field = Field::new(
        targets
            .iter()
            .filter(|(_, _, owner, ..)| !owner.is_neutral())
            // A finished wonder can't be attacked.
            .filter(|(.., (wonder, site))| !wonder || *site)
            .filter_map(|(entity, sim, owner, pos, unit, building, _)| {
                let (kind, radius, armor) = match (unit, building) {
                    (Some(unit), _) => (
                        MarkKind::Unit(unit.unit_type),
                        UNIT_RADIUS,
                        game_data
                            .unit_defs
                            .for_player(owner.player_id, unit.unit_type, unit.tier)
                            .map_or(0, |d| d.armor)
                            + *armor_bonus
                                .entry((owner.player_id, unit.unit_type))
                                .or_insert_with(|| {
                                    modifiers.get(owner.player_id).armor(unit.unit_type)
                                }),
                    ),
                    (None, Some(b)) => (
                        MarkKind::Building(b.building_type),
                        b.footprint as f32 / 2.0,
                        game_data
                            .building_defs
                            .for_type(b.building_type)
                            .map_or(0, |d| d.armor)
                            + u32::from(
                                b.building_type == BuildingType::TownCenter
                                    && inside.contains_key(&sim.id),
                            ),
                    ),
                    (None, None) => return None,
                };
                Some(Mark {
                    id: sim.id,
                    entity,
                    owner: owner.player_id,
                    x: pos.x,
                    z: pos.z,
                    radius,
                    kind,
                    tier: unit.map_or(1, |u| u.tier),
                    armor,
                })
            })
            .collect(),
    );
    // Each player's attack bonus, worked out once a tick: for a unit type
    // at a tier (its bonus is a share of that tier's attack), or for their
    // towers (`None`).
    let mut attack_bonus: BTreeMap<(PlayerId, Option<(UnitType, u8)>), i32> = BTreeMap::new();

    let mut order: Vec<(EntityId, Entity)> = fighters
        .iter()
        .map(|(entity, sim, ..)| (sim.id, entity))
        .collect();
    order.sort_by_key(|(id, _)| *id);

    let now = tick.tick();
    sim_world.naval_fire.clear();
    let mut hits: Vec<Hit> = Vec::new();
    for (id, entity) in order {
        let Ok((
            _,
            _,
            owner,
            pos,
            unit,
            mut stats,
            mut fighter,
            (move_target, unreached),
            mut task,
            mobility,
            velocity,
        )) = fighters.get_mut(entity)
        else {
            continue;
        };
        stats.tick_cooldown();
        let Some(def) = game_data
            .unit_defs
            .for_player(owner.player_id, unit.unit_type, unit.tier)
        else {
            continue;
        };
        if !def.fights() {
            continue;
        }
        let me = owner.player_id;
        let here = (pos.x, pos.z);
        let domain = mobility.map_or(Domain::Land, |m| m.0);
        let citizen = task.is_some();
        // Only ships fight on the water. Anyone else rowing across it strikes
        // nothing until it is ashore, and takes on only what it can hit from
        // land: anything on land, or something on the water already in its
        // reach from where it stands ashore (archers at a ship by the beach).
        let ship = def.domain == Domain::Sea;
        let afloat = !ship && !map.0.is_land(here.0, here.1);
        // Allow melee soldiers one navigation cell at the edge of a
        // five-tile city so a line can attack without stacking on a corner.
        // Smaller targets and wall pieces still require ordinary contact.
        let city_reach = if unit.unit_type.is_land_military() && !def.is_ranged() {
            0.5
        } else {
            0.0
        };
        // Allow half a unit radius of give when the next rank bumps an
        // engaged soldier. Acquiring a target still takes the full approach.
        let engaged = fighter
            .target
            .filter(|_| fighter.in_range && unit.unit_type.is_land_military());
        let within_range = |mark: &Mark| {
            let city = mark.kind == MarkKind::Building(BuildingType::TownCenter);
            let range = def.attack_range + if city { city_reach } else { 0.0 };
            let contact = engaged == Some(mark.id)
                && matches!(mark.kind, MarkKind::Unit(other) if other.is_land_military());
            let slack = if contact { UNIT_RADIUS * 0.5 } else { 0.0 };
            edge_distance(here, mark) <= range + slack
        };
        let in_reach = |mark: &Mark| !afloat && within_range(mark);
        let from_land = |mark: &Mark| ship || map.0.is_land(mark.x, mark.z) || in_reach(mark);
        // Somewhere it can fight from: within reach, or where it can go (on
        // foot, only on the land it stands on).
        let reachable = |mark: &Mark| {
            from_land(mark)
                && (within_range(mark)
                    || (domain.allows(&map.0, mark.x, mark.z)
                        && (domain != Domain::Land
                            || regions.at(here.0, here.1) == regions.at(mark.x, mark.z))))
        };

        // The target it already has, if that is still an enemy standing
        // where it can fight it.
        if let CombatOrder::Attack(target) = fighter.order {
            match field.enemy(target, me) {
                Some(index) if from_land(&field.marks[index]) => fighter.target = Some(target),
                _ => {
                    fighter.order = CombatOrder::None;
                    fighter.target = None;
                }
            }
        }
        let mut current = fighter
            .target
            .and_then(|t| field.enemy(t, me))
            .filter(|&index| from_land(&field.marks[index]));
        // A chase that lost its way (water, or no path) is given up.
        let mut cut_off = false;
        if let (Some(_), Some(chase)) = (current, fighter.chase) {
            if move_target.is_none()
                && shared::distance(here.0, here.1, chase.0, chase.1) > CHASE_SLACK
            {
                cut_off = true;
                current = None;
                fighter.chase = None;
                if matches!(fighter.order, CombatOrder::Attack(_)) {
                    fighter.order = CombatOrder::None;
                }
            }
        }
        // A citizen has no stance of its own: it goes a little way after
        // whoever struck it and then back to its work.
        let stance = if citizen {
            Stance::Defensive
        } else {
            fighter.stance
        };
        // A fight it took on by itself: every one but an order to attack
        // something.
        let own_fight = !matches!(fighter.order, CombatOrder::Attack(_));
        // Holding its ground it strikes only from where it stands.
        let holding = own_fight && stance == Stance::HoldGround;
        if holding {
            current = current.filter(|&index| in_reach(&field.marks[index]));
        }
        // Standing idle or on patrol, a defensive unit keeps to the place
        // it took the fight on at: the fight ends once it has strayed too
        // far from there.
        let kept_near = stance == Stance::Defensive
            && matches!(
                fighter.order,
                CombatOrder::None | CombatOrder::Patrol { .. }
            );
        // Then it walks back, and takes on nobody on the way: not even the
        // enemy it gave up, still in sight. On patrol it is walking back
        // while it has that place and no target.
        let mut walking_back = matches!(fighter.order, CombatOrder::Patrol { .. })
            && fighter.target.is_none()
            && fighter.anchor.is_some();
        if let (Some(_), Some(anchor), true) = (current, fighter.anchor, kept_near) {
            let leash = if citizen { CITIZEN_LEASH } else { LEASH };
            if shared::distance(here.0, here.1, anchor.0, anchor.1) > leash {
                current = None;
                walking_back = true;
            }
        }

        // Look for a fight: soldiers standing idle, attack-moving or on
        // patrol take on what they see; anyone hit strikes back. One
        // holding its ground does both only within its reach.
        let provoker = fighter
            .provoked_by
            .take()
            .and_then(|t| field.enemy(t, me))
            .filter(|&index| reachable(&field.marks[index]))
            .filter(|&index| !holding || in_reach(&field.marks[index]));
        // Whom no wall keeps it from.
        let open_to = |mark: &Mark| {
            in_reach(mark) || !field.walled_off(&obstacles, me, here, (mark.x, mark.z))
        };
        // Everyone looks round every few ticks, each on its own.
        let looks = (now + id.0) % SCAN_EVERY == 0;
        // Its way has led it as near as it gets to somebody, and they are still
        // out of reach: a citizen can be at work in between a mine and the
        // rocks round it. It looks for something else to take on (told to
        // attack them, it takes on nothing else and waits).
        let out_of_reach = current.filter(|&index| {
            let mark = &field.marks[index];
            looks
                && matches!(mark.kind, MarkKind::Unit(_))
                && !in_reach(mark)
                && fighter.chase.is_some_and(|chase| match move_target {
                    // A goal that isn't free is moved to the free spot nearest
                    // it.
                    Some(to) => {
                        shared::distance(to.x, to.z, chase.0, chase.1)
                            > def.attack_range + 2.0 * UNIT_RADIUS
                    }
                    None => unreached,
                })
        });
        if out_of_reach.is_some() {
            cut_off = true;
            current = None;
        }
        // Ships hold their place and shoot what is in reach, unless told to
        // go after what they see.
        let keeps_place = holding || (domain == Domain::Sea && stance != Stance::Aggressive);
        // Whoever has taken on a building by itself turns on the soldiers who
        // strike it or come near. Siege engines and heavy warships, made for
        // buildings, stay at it.
        let at_a_building = own_fight
            && !citizen
            && def.vs_units >= 100
            && current
                .is_some_and(|index| matches!(field.marks[index].kind, MarkKind::Building(_)));
        if at_a_building {
            let soldier =
                |mark: &Mark| matches!(mark.kind, MarkKind::Unit(unit) if unit.is_military());
            let near = if keeps_place {
                def.attack_range
            } else {
                TURNS_ON.max(def.attack_range)
            };
            current = provoker
                .filter(|&index| soldier(&field.marks[index]) && open_to(&field.marks[index]))
                .or_else(|| {
                    looks
                        .then(|| {
                            field.nearest(me, here, near, |mark| {
                                soldier(mark) && reachable(mark) && open_to(mark)
                            })
                        })
                        .flatten()
                })
                .or(current);
        }
        if current.is_none() {
            let free = match fighter.order {
                CombatOrder::AttackMove { .. } => true,
                CombatOrder::Attack(_) => false,
                CombatOrder::None => {
                    !walking_back && (move_target.is_none() || fighter.chase.is_some())
                }
                CombatOrder::Patrol { .. } => !walking_back,
            };
            if free {
                if citizen {
                    current = provoker
                        .filter(|&index| edge_distance(here, &field.marks[index]) <= CITIZEN_LEASH);
                } else {
                    // Whoever it just couldn't get at isn't worth another try,
                    // or it would walk back and try again for good: it takes on
                    // whoever it can walk straight to, or else what is in its
                    // way, the wall or the mine.
                    let worth_it = |mark: &Mark| {
                        let walker = Walker::new(&obstacles, None, here.0, here.1)
                            .on(domain)
                            .of(me);
                        !cut_off
                            || in_reach(mark)
                            || clear_line(&map.0, &obstacles, &walker, here, (mark.x, mark.z))
                    };
                    // An attack-move that has a way to where it goes passes
                    // walls by, and gates that shoot at it.
                    let gets_there = move_target.is_some()
                        && !unreached
                        && matches!(fighter.order, CombatOrder::AttackMove { .. });
                    let passes = |mark: &Mark| {
                        gets_there
                            && matches!(mark.kind, MarkKind::Building(kind) if kind.is_wall())
                    };
                    current = provoker.filter(|&index| {
                        let mark = &field.marks[index];
                        worth_it(mark) && !passes(mark)
                    });
                    let looking = cut_off
                        || fighter.chase.is_some()
                        || fighter.order != CombatOrder::None
                        || looks;
                    if current.is_none() && looking {
                        let reach = if keeps_place {
                            def.attack_range + city_reach
                        } else {
                            def.sight
                        };
                        let wanted = |m: &Mark| reachable(m) && (!holding || in_reach(m));
                        current = field
                            .nearest(me, here, reach, |m| {
                                matches!(m.kind, MarkKind::Unit(_)) && wanted(m) && worth_it(m)
                            })
                            .or_else(|| {
                                field.nearest(me, here, reach, |m| {
                                    matches!(m.kind, MarkKind::Building(_))
                                        && wanted(m)
                                        && !passes(m)
                                })
                            });
                    }
                }
            }
        }
        if let Some(index) = out_of_reach {
            if current.is_some() {
                fighter.chase = None;
            } else {
                // Nothing else to do: it waits for them to come out.
                current = Some(index);
            }
        }
        // Where a defensive unit goes back to.
        if current.is_some() && kept_near {
            fighter.anchor.get_or_insert(here);
        }

        // While it loads, whoever keeps its distance rides off from soldiers
        // who come to strike it and couldn't catch it.
        let loads = stats.cooldown_remaining > TURNS_ROUND;
        let rides_off = (def.skirmishes && loads && !holding && !afloat)
            .then(|| {
                let comes = |mark: &Mark| {
                    let MarkKind::Unit(unit) = mark.kind else {
                        return false;
                    };
                    let them = game_data.unit_defs.for_player(mark.owner, unit, mark.tier);
                    unit.is_military()
                        && them.is_some_and(|d| d.fights() && !d.is_ranged() && d.speed < def.speed)
                };
                let (dx, dz) = field.away_from(me, here, TOO_NEAR, comes)?;
                // On its way already.
                if let (Some(to), Some(_)) = (fighter.chase, move_target) {
                    let left = (to.0 - here.0, to.1 - here.1);
                    if left.0 * dx + left.1 * dz > 0.0 && left.0.abs() + left.1.abs() > 1.0 {
                        return Some(to);
                    }
                }
                let walker = Walker::new(&obstacles, None, here.0, here.1)
                    .on(domain)
                    .of(me);
                WAYS_OFF
                    .map(|(cos, sin)| {
                        let (wx, wz) = (dx * cos - dz * sin, dz * cos + dx * sin);
                        (here.0 + wx * RIDES_OFF, here.1 + wz * RIDES_OFF)
                    })
                    .into_iter()
                    .filter(|to| {
                        fighter
                            .anchor
                            .is_none_or(|post| shared::distance(to.0, to.1, post.0, post.1) < LEASH)
                    })
                    .find(|&to| {
                        map.0.is_land(to.0, to.1)
                            && clear_line(&map.0, &obstacles, &walker, here, to)
                    })
            })
            .flatten();

        match current {
            Some(index) if rides_off.is_some() => {
                let mark = &field.marks[index];
                fighter.target = Some(mark.id);
                fighter.in_range = in_reach(mark);
                if let Some(to) = rides_off.filter(|to| fighter.chase != Some(*to)) {
                    commands.entity(entity).insert(MoveTarget {
                        x: to.0,
                        z: to.1,
                        stop_on_arrival: false,
                    });
                    fighter.chase = Some(to);
                }
            }
            Some(index) => {
                let mark = &field.marks[index];
                if fighter.target.is_none() {
                    // A citizen leaves its work to fight, and goes back
                    // afterwards.
                    if let Some(task) = task.as_mut() {
                        task.arrived = false;
                    }
                }
                fighter.target = Some(mark.id);
                if in_reach(mark) {
                    fighter.in_range = true;
                    fighter.chase = None;
                    if move_target.is_some() {
                        commands.entity(entity).remove::<(MoveTarget, Path)>();
                    }
                    if let Some(mut velocity) = velocity {
                        *velocity = Velocity::zero();
                    }
                    if stats.can_attack() {
                        let bonus = *attack_bonus
                            .entry((me, Some((unit.unit_type, unit.tier))))
                            .or_insert_with(|| {
                                modifiers.get(me).attack_bonus(unit.unit_type, def.attack)
                            });
                        hits.push(Hit {
                            victim: index,
                            damage: blow(def, mark.kind, mark.armor, bonus),
                            by_player: me,
                            by_unit: id,
                        });
                        stats.start_cooldown();
                        fighter.strikes = fighter.strikes.wrapping_add(1);
                        if def.flak.is_some() {
                            sim_world.naval_fire.push(shared::NavalShot {
                                ship: id,
                                target: mark.id,
                                flak: false,
                            });
                        }
                    }
                } else {
                    fighter.in_range = false;
                    // Afloat, it makes for the shore it can strike from.
                    let goal = afloat
                        .then(|| landing(&map.0, &obstacles, here, mark, def.attack_range))
                        .flatten()
                        .unwrap_or_else(|| chase_goal(here, mark));
                    // Plan a new path only once the target has moved well
                    // away from where the last one led.
                    let slack = (shared::distance(here.0, here.1, goal.0, goal.1) * 0.25).max(1.0);
                    let stale = fighter
                        .chase
                        .is_none_or(|c| shared::distance(c.0, c.1, goal.0, goal.1) > slack);
                    if stale || move_target.is_none() {
                        commands.entity(entity).insert(MoveTarget {
                            x: goal.0,
                            z: goal.1,
                            stop_on_arrival: false,
                        });
                        fighter.chase = Some(goal);
                    }
                }
            }
            None => {
                let was_fighting = fighter.target.take().is_some();
                let was_chasing = fighter.chase.take().is_some();
                fighter.in_range = false;
                match fighter.order {
                    CombatOrder::AttackMove { x, z } => {
                        if was_fighting || was_chasing {
                            // On its way again after a fight (striking from
                            // where it stood dropped its move).
                            commands.entity(entity).insert(MoveTarget::new(x, z));
                        } else if move_target.is_none() {
                            // There, or as near as it could get.
                            fighter.order = CombatOrder::None;
                        }
                    }
                    CombatOrder::Attack(_) => {}
                    CombatOrder::Patrol { from, to, outbound } => {
                        let goal = if outbound { to } else { from };
                        if was_fighting || was_chasing {
                            // On its way again after a fight: straight on,
                            // or first back to where it left its way if
                            // the fight drew it too far.
                            let next = match fighter.anchor {
                                Some(back) if walking_back => back,
                                _ => {
                                    fighter.anchor = None;
                                    goal
                                }
                            };
                            commands
                                .entity(entity)
                                .insert(MoveTarget::new(next.0, next.1));
                        } else if move_target.is_none() {
                            if fighter.anchor.take().is_some() {
                                // Back where it left its way.
                                commands
                                    .entity(entity)
                                    .insert(MoveTarget::new(goal.0, goal.1));
                            } else {
                                // At the end, or as near as it could get,
                                // which is the end from now on: it turns
                                // round.
                                let short =
                                    shared::distance(here.0, here.1, goal.0, goal.1) > CHASE_SLACK;
                                let (from, to) = match (short, outbound) {
                                    (false, _) => (from, to),
                                    (true, true) => (from, here),
                                    (true, false) => (here, to),
                                };
                                if shared::distance(from.0, from.1, to.0, to.1) < PATROL_MIN {
                                    // Nowhere to walk to.
                                    fighter.order = CombatOrder::None;
                                } else {
                                    let outbound = !outbound;
                                    fighter.order = CombatOrder::Patrol { from, to, outbound };
                                    let next = if outbound { to } else { from };
                                    commands
                                        .entity(entity)
                                        .insert(MoveTarget::new(next.0, next.1));
                                }
                            }
                        }
                    }
                    CombatOrder::None => {
                        if was_fighting || was_chasing {
                            let back = fighter.anchor.take();
                            match task.as_mut() {
                                // Back to work: `dispatch_citizens` walks it.
                                Some(task) if task.building().is_some() => {
                                    task.arrived = false;
                                    commands.entity(entity).remove::<(MoveTarget, Path)>();
                                }
                                _ => match back {
                                    Some((x, z)) => {
                                        commands.entity(entity).insert(MoveTarget::new(x, z));
                                    }
                                    None => {
                                        commands.entity(entity).remove::<(MoveTarget, Path)>();
                                    }
                                },
                            }
                        }
                    }
                }
            }
        }
    }

    // Then the towers loose their volleys, in id order: town centers armed
    // by a temple among them.
    let armed = armed_town_centers(&game_data, &modifiers, &territory, &temples);
    tower_volleys(
        &game_data,
        &sim_world,
        &armed,
        &modifiers,
        &field,
        &mut towers,
        &inside,
        &mut attack_bonus,
        &mut hits,
    );

    // The blows land, in the order they were struck.
    for hit in hits {
        let mark = &field.marks[hit.victim];
        if let Ok(mut health) = health.get_mut(mark.entity) {
            health.damage(hit.damage);
        }
        match mark.kind {
            MarkKind::Building(_) => {
                commands.entity(mark.entity).insert(LastHit(hit.by_player));
            }
            MarkKind::Unit(_) => {
                if let Ok((.., mut fighter, _, task, _, _)) = fighters.get_mut(mark.entity) {
                    // A fleeing citizen keeps running and doesn't carry
                    // a grudge from the last step into the city.
                    if !task.is_some_and(|t| matches!(t.task, Task::Shelter { .. })) {
                        fighter.provoked_by.get_or_insert(hit.by_unit);
                    }
                }
            }
        }
    }
}

/// From the walls of a building centred on `at`, `half` tiles each way, to
/// the edge of `mark` (a unit's room).
fn from_walls(at: (f32, f32), half: f32, mark: &Mark) -> f32 {
    let dx = ((mark.x - at.0).abs() - half).max(0.0);
    let dz = ((mark.z - at.1).abs() - half).max(0.0);
    ((dx * dx + dz * dz).sqrt() - mark.radius).max(0.0)
}

/// Every finished, settled building that shoots keeps on its target while
/// it is still an enemy unit in reach of its walls, or else takes the
/// nearest (lowest id on a tie), and looses a volley whenever its cooldown
/// is up: its arrows, plus one per soldier garrisoned in it, each a blow
/// from the building's attack and its owner's attack research, less the
/// target's armour. The building counts as the striker, so the target turns
/// on it. A gate uses its current owner's highest gate upgrade.
fn tower_volleys(
    game_data: &GameData,
    sim_world: &SimWorld,
    armed: &BTreeMap<EntityId, BuildingAttack>,
    modifiers: &PlayerModifiers,
    field: &Field,
    towers: &mut Towers,
    inside: &BTreeMap<EntityId, u32>,
    attack_bonus: &mut BTreeMap<(PlayerId, Option<(UnitType, u8)>), i32>,
    hits: &mut Vec<Hit>,
) {
    let mut order: Vec<(EntityId, Entity)> = towers
        .iter()
        .map(|(entity, sim, ..)| (sim.id, entity))
        .collect();
    if order.is_empty() {
        return;
    }
    order.sort_by_key(|(id, _)| *id);
    for (id, entity) in order {
        let Ok((_, _, owner, pos, building, mut tower)) = towers.get_mut(entity) else {
            continue;
        };
        let me = owner.player_id;
        let def = game_data.building_defs.for_type(building.building_type);
        let Some(attack) = def
            .and_then(|def| def.attack)
            .or_else(|| armed.get(&id).copied())
            .or_else(|| def?.highest_gate_attack(&sim_world.get_player(me)?.gate_upgrades))
        else {
            continue;
        };
        tower.cooldown = tower.cooldown.saturating_sub(1);
        let at = (pos.x, pos.z);
        let half = building.footprint as f32 / 2.0;
        let in_reach = |mark: &Mark| {
            matches!(mark.kind, MarkKind::Unit(_)) && from_walls(at, half, mark) <= attack.range
        };
        let current = tower
            .target
            .and_then(|target| field.enemy(target, me))
            .filter(|&index| in_reach(&field.marks[index]))
            .or_else(|| field.nearest_to_walls(me, at, half, attack.range, &in_reach));
        tower.target = current.map(|index| field.marks[index].id);
        let Some(index) = current else {
            continue;
        };
        if tower.cooldown > 0 {
            continue;
        }
        let mark = &field.marks[index];
        let bonus = *attack_bonus
            .entry((me, None))
            .or_insert_with(|| modifiers.get(me).unit_attack_bonus);
        let damage = crate::data::unit_data::blow(attack.attack, bonus, 100, mark.armor);
        let arrows = attack.volley(inside.get(&id).copied().unwrap_or(0));
        for _ in 0..arrows {
            hits.push(Hit {
                victim: index,
                damage,
                by_player: me,
                by_unit: id,
            });
        }
        tower.cooldown = attack.cooldown_ticks;
        tower.strikes = tower.strikes.wrapping_add(arrows);
    }
}

/// The town centers that shoot, each with the attack a temple in its city
/// arms it with (`arms_city`), its range raised by its owner's religion
/// research. A temple arms the town center of the city it stands in
/// (`Territory::city_at`); were there two in one city, the older counts.
pub fn armed_town_centers(
    game_data: &GameData,
    modifiers: &PlayerModifiers,
    territory: &TerritoryMap,
    temples: &Temples,
) -> BTreeMap<EntityId, BuildingAttack> {
    let mut order: Vec<_> = temples.iter().collect();
    order.sort_by_key(|(sim, ..)| sim.id);
    let mut armed = BTreeMap::new();
    for (_, owner, pos, building) in order {
        let Some(mut attack) = game_data
            .building_defs
            .for_type(building.building_type)
            .and_then(|def| def.arms_city)
        else {
            continue;
        };
        let Some(city) = territory.0.city_at(owner.player_id, pos.x, pos.z) else {
            continue;
        };
        attack.range += modifiers.get(owner.player_id).city_range_bonus as f32;
        armed.entry(EntityId(city.id)).or_insert(attack);
    }
    armed
}

/// One blow from a unit of `def` at a target of `kind` with `armor`.
fn blow(def: &UnitDef, kind: MarkKind, armor: u32, bonus: i32) -> u32 {
    match kind {
        MarkKind::Unit(unit) => def.damage_to_unit(unit, armor, bonus),
        MarkKind::Building(_) => def.damage_to_building(armor, bonus),
    }
}

/// A finished town center at no health goes to the player who struck the
/// last blow, with a third of its health, and so does every building of its
/// old owner on its land. All of them assimilate.
pub fn capture_system(world: &mut World) {
    let mut towns = world.query_filtered::<
        (Entity, &SimEntity, &Owner, &Health, Option<&LastHit>),
        (With<TownCenter>, Without<UnderConstruction>),
    >();
    let mut fallen: Vec<(EntityId, Entity, PlayerId, Option<PlayerId>)> = towns
        .iter(world)
        .filter(|(.., health, _)| health.is_dead())
        .map(|(entity, sim, owner, _, hit)| (sim.id, entity, owner.player_id, hit.map(|h| h.0)))
        .collect();
    fallen.sort_by_key(|(id, ..)| *id);
    for (_, entity, owner, by) in fallen {
        let captor = by.filter(|by| *by != owner);
        if let Some(captor) = captor {
            transfer_city(world, entity, captor);
        }
        if let Some(mut health) = world.get_mut::<Health>(entity) {
            health.current = if captor.is_some() {
                (health.max / 3).max(1)
            } else {
                1
            };
        }
    }
}

/// Hand the city of town center `city` to `to`: the town center and every
/// building of its owner on the land it holds, with anyone working inside
/// them. Squadrons on the ground at its airfield are lost, as if that had
/// been destroyed. The buildings' queues are emptied and paid back to the
/// old owner, and they assimilate. The old owner's citizens working there go
/// idle (`citizen_system`).
fn transfer_city(world: &mut World, city: Entity, to: PlayerId) {
    let ticks = ASSIMILATION_SECONDS * world.resource::<TickScheduler>().tick_rate.max(1);
    let (Some(city_id), Some(from)) = (
        world.get::<SimEntity>(city).map(|sim| sim.id),
        world.get::<Owner>(city).map(|owner| owner.player_id),
    ) else {
        return;
    };
    let members: Vec<(EntityId, Entity)> =
        world.resource_scope(|world, territory: Mut<TerritoryMap>| {
            let mut buildings =
                world.query::<(Entity, &SimEntity, &Owner, &SimPosition, &Building)>();
            let mut members: Vec<(EntityId, Entity)> = buildings
                .iter(world)
                .filter(|(entity, _, owner, pos, building)| {
                    let land = &territory.0;
                    // What stands on the city's land, and a piece of wall
                    // past the border (`walls::PAST_BORDER`) nearest it.
                    let holding = match land.claim_holding(from, pos.x, pos.z) {
                        Some(claim) => Some(claim),
                        None if building.building_type.is_wall()
                            && land.owner_at(pos.x, pos.z) != Some(from) =>
                        {
                            land.nearest_claim(from, pos.x, pos.z)
                        }
                        None => None,
                    };
                    *entity == city
                        || (owner.player_id == from
                            && holding.is_some_and(|claim| claim.id == city_id.0))
                })
                .map(|(entity, sim, ..)| (sim.id, entity))
                .collect();
            members.sort_by_key(|(id, _)| *id);
            members
        });

    // A garrison comes out first, still its owner's; those working inside
    // (a university's scholars) go with the building.
    let strongholds: BTreeMap<EntityId, ((f32, f32), u32)> = members
        .iter()
        .filter_map(|(id, entity)| {
            let building = world.get::<Building>(*entity)?;
            let holds = world
                .resource::<GameData>()
                .building_defs
                .for_type(building.building_type)
                .is_some_and(|def| def.garrison.is_some());
            let pos = world.get::<SimPosition>(*entity)?;
            holds.then_some((*id, ((pos.x, pos.z), building.footprint)))
        })
        .collect();
    let mut garrisons: BTreeMap<EntityId, Vec<(EntityId, Entity)>> = BTreeMap::new();
    let mut within = world.query::<(Entity, &SimEntity, &Inside)>();
    for (entity, sim, inside) in within.iter(world) {
        if strongholds.contains_key(&inside.0) {
            garrisons
                .entry(inside.0)
                .or_default()
                .push((sim.id, entity));
        }
    }
    for (building, mut units) in garrisons {
        let Some(&(at, footprint)) = strongholds.get(&building) else {
            continue;
        };
        units.sort_by_key(|(id, _)| *id);
        let spots = garrison_exits(
            &world.resource::<WorldMap>().0,
            world.resource::<crate::systems::Obstacles>(),
            at,
            footprint,
            units.len(),
        );
        for ((_, entity), (x, z)) in units.into_iter().zip(spots) {
            let mut unit = world.entity_mut(entity);
            unit.remove::<Inside>();
            unit.insert(SimPosition::new(x, z));
        }
    }

    // A captured city's sheltered citizens come out under their old
    // owner's flag in town_bell_system, along with anyone still on the way.
    let mut inside = world.query_filtered::<
        (&Inside, &Unit, &mut Owner, &mut Health, Has<Squadron>),
        Without<Citizen>,
    >();
    let mut moved_inside: Vec<(EntityId, UnitType)> = Vec::new();
    let member_ids: Vec<EntityId> = members.iter().map(|(id, _)| *id).collect();
    for (within, unit, mut owner, mut health, squadron) in inside.iter_mut(world) {
        if !member_ids.contains(&within.0) || owner.player_id != from {
            continue;
        }
        if squadron {
            // `death_system` comes next and clears it away.
            health.current = 0;
            continue;
        }
        owner.player_id = to;
        moved_inside.push((within.0, unit.unit_type));
    }

    let federation = world
        .resource::<PlayerModifiers>()
        .get(to)
        .has_project(shared::LibraryProject::WorldFederation);
    let mut refunds: Vec<ProductionItem> = Vec::new();
    let mut finished_types: Vec<BuildingType> = Vec::new();
    for (_, entity) in &members {
        let mut e = world.entity_mut(*entity);
        if let Some(mut owner) = e.get_mut::<Owner>() {
            owner.player_id = to;
        }
        if let Some(mut queue) = e.get_mut::<ProductionQueue>() {
            refunds.extend(queue.items.drain(..));
            queue.rally = None;
        }
        if !e.contains::<UnderConstruction>() {
            if let Some(building) = e.get::<Building>() {
                finished_types.push(building.building_type);
            }
        }
        e.remove::<LastHit>();
        // A transfer can also follow defeat, after the countdown ran.
        if federation && !e.contains::<TownCenter>() && !e.contains::<Wonder>() {
            e.remove::<Assimilating>();
        } else {
            e.insert(Assimilating {
                ticks_left: ticks,
                from,
            });
        }
        // A castle forgets whom it was shooting at.
        if let Some(mut tower) = e.get_mut::<Tower>() {
            tower.target = None;
        }
    }
    let cap_moved: u32 = finished_types
        .iter()
        .filter_map(|b| world.resource::<GameData>().building_defs.for_type(*b))
        .map(|def| def.population)
        .sum();

    let population: u32 = moved_inside
        .iter()
        .map(|(_, unit)| {
            world
                .resource::<GameData>()
                .unit_defs
                .for_type(*unit)
                .map_or(1, |def| def.population)
        })
        .sum();
    let mut sim_world = world.resource_mut::<SimWorld>();
    if let Some(state) = sim_world.get_player_mut(from) {
        for item in &refunds {
            state.add_resources(&item.cost);
            if let shared::QueueKind::Unit(unit) = item.kind {
                if let Some(count) = state.ordered.get_mut(&unit) {
                    *count = count.saturating_sub(1);
                }
            }
        }
        state.population_cap = state.population_cap.saturating_sub(cap_moved);
        state.population = state.population.saturating_sub(population);
    }
    if let Some(state) = sim_world.get_player_mut(to) {
        state.population_cap += cap_moved;
        state.population += population;
    }
}

/// Count assimilation down, put out the players who have lost, keep land
/// shares and countdowns, and name the winner. In Classic a last survivor
/// beats either countdown, and land beats wonders if both finish together.
pub fn victory_system(world: &mut World, mut land: Local<LandHeld>) {
    let rate = u64::from(world.resource::<TickScheduler>().tick_rate.max(1));
    let now = world.resource::<TickScheduler>().tick();
    let condition = world
        .get_resource::<Victory>()
        .map_or(VictoryCondition::default(), |v| v.0);

    // Assimilation runs out.
    let mut settling = world.query::<(
        Entity,
        &SimEntity,
        &Owner,
        &mut Assimilating,
        Has<TownCenter>,
        Has<Wonder>,
    )>();
    let mut settled: Vec<(EntityId, Entity, PlayerId, PlayerId, bool)> = Vec::new();
    // World Federation settles buildings taken before it was researched,
    // too. City recapture and wonder victory still get the full countdown.
    world.resource_scope(|world, modifiers: Mut<PlayerModifiers>| {
        for (entity, sim, owner, mut assimilating, town, wonder) in settling.iter_mut(world) {
            assimilating.ticks_left = assimilating.ticks_left.saturating_sub(1);
            if assimilating.ticks_left == 0
                || (!town
                    && !wonder
                    && modifiers
                        .get(owner.player_id)
                        .has_project(shared::LibraryProject::WorldFederation))
            {
                settled.push((sim.id, entity, owner.player_id, assimilating.from, town));
            }
        }
    });
    settled.sort_by_key(|(id, ..)| *id);
    for (_, entity, ..) in &settled {
        world.entity_mut(*entity).remove::<Assimilating>();
    }

    // A city that has settled under its captor may put out the player it
    // was taken from: for good if it was their capital (in a capital
    // match), or if they hold no city and none of theirs can still be taken
    // back. The capital's first owner too, when somebody took it on from
    // whoever took it from them.
    for (city, entity, _, from, town) in settled {
        if !town {
            continue;
        }
        for (player, capital) in contenders(world) {
            // Whose it is now: putting somebody out can have moved it on.
            let holder = world.get::<Owner>(entity).map(|owner| owner.player_id);
            let Some(captor) = holder.filter(|holder| *holder != player) else {
                continue;
            };
            if player != from && capital != city {
                continue;
            }
            let lost_capital = matches!(
                condition,
                VictoryCondition::Capital | VictoryCondition::Classic
            ) && capital == city;
            if lost_capital || (!holds_a_city(world, player) && !can_take_back(world, player)) {
                defeat(world, player, captor);
            }
        }
    }

    // Players who gave up this tick leave the map.
    let resigning: Vec<PlayerId> = world
        .resource::<SimWorld>()
        .players
        .values()
        // (Whoever has won has nothing left to give up.)
        .filter(|state| state.resigned && state.status == PlayerStatus::Playing)
        .map(|state| state.id)
        .collect();
    for &player in &resigning {
        resign(world, player);
    }
    if condition == VictoryCondition::Classic && !resigning.is_empty() {
        // A resigning captor takes the captured capital off the map. Its
        // founder has nothing to retake, even if they hold another city.
        // That city could itself be another contender's capital.
        while let Some((player, _)) = contenders(world).into_iter().find(|(_, capital)| {
            world
                .resource::<SimWorld>()
                .get_bevy_entity(*capital)
                .is_none()
        }) {
            vanish(world, player);
        }
    }

    // Nobody can put out a player who has no city and will get none back: the
    // one who took their last left the map and it with them, or lost it to
    // somebody else.
    let mut towns = world.query_filtered::<
        (&SimEntity, &Owner, Option<&Assimilating>),
        (With<TownCenter>, Without<UnderConstruction>),
    >();
    let towns: Vec<(EntityId, PlayerId, Option<PlayerId>)> = towns
        .iter(world)
        .map(|(sim, owner, taken)| (sim.id, owner.player_id, taken.map(|a| a.from)))
        .collect();
    for (player, capital) in contenders(world) {
        // As `holds_a_city` and `can_take_back` have it.
        let hopes = |&(city, holder, from): &(EntityId, PlayerId, Option<PlayerId>)| {
            holder == player || from.is_some_and(|from| from == player || city == capital)
        };
        if !towns.iter().any(hopes) {
            vanish(world, player);
        }
    }

    // Once the final launch is accepted, no victory can pre-empt its
    // impact. All blasts due this tick and their deaths have run.
    let sim = world.resource::<SimWorld>();
    if let Some(impact) = sim.missiles.final_impact(sim.players.len()) {
        if impact <= now || condition == VictoryCondition::Classic {
            for state in world.resource_mut::<SimWorld>().players.values_mut() {
                // The launch ends both Classic races. The draw waits for impact.
                state.wins_at = None;
                state.classic = Default::default();
                if impact <= now && state.status == PlayerStatus::Playing {
                    state.status = PlayerStatus::Draw;
                }
            }
        }
        return;
    }

    // Only finished, settled towns count. Losing the capital just before
    // the Hold deadline makes the player take it back before they can win.
    if let Some(battle) = world.get_resource::<Encounter>() {
        let human = PlayerId::PLAYER_1;
        let own = |&(_, holder, from): &(EntityId, PlayerId, Option<PlayerId>)| {
            holder == human && from.is_none()
        };
        let accomplished = match battle.objective {
            Objective::Capital => false,
            Objective::Hold => battle.hold_ticks_left(now, rate as u32) == Some(0),
            Objective::Settle => towns.iter().filter(|t| own(t)).count() >= 2,
        };
        if accomplished
            && world
                .resource::<SimWorld>()
                .get_player(human)
                .is_some_and(|state| {
                    state.status == PlayerStatus::Playing
                        && towns
                            .iter()
                            .any(|city| Some(city.0) == state.capital && own(city))
                })
        {
            win_outright(world, human);
        }
    }

    // Land shares, every whole second, in every match: the history's figures
    // read them.
    if now % rate == 0 {
        if condition == VictoryCondition::Classic {
            // The border map is from the start of the tick. A city lost
            // on the very last tick must be able to stop a Classic win,
            // even if the old owner still has four other settled cities.
            world
                .run_system_cached(crate::systems::territory_system)
                .expect("the match has a map and borders");
        }
        land.follow(
            &world.resource::<WorldMap>().0,
            &world.resource::<TerritoryMap>().0,
        );
        let LandHeld { held, all, .. } = &*land;
        for state in world.resource_mut::<SimWorld>().players.values_mut() {
            state.land_share = permille(held[usize::from(state.id.0)], *all);
        }
        if matches!(
            condition,
            VictoryCondition::Territory | VictoryCondition::Classic
        ) {
            if let Some(winner) = count_down(world, held, now, rate, condition) {
                win_outright(world, winner);
            }
        }
    }

    // A wonders match: the first to hold enough wonders wins. Looked at
    // every tick, so the match ends as the wonder is finished (or as the
    // city it came with settles).
    if condition == VictoryCondition::Wonders {
        let held = wonders_held_by(world);
        // Whoever holds the most; between equals, the lower id.
        let mut leader: Option<(u32, PlayerId)> = None;
        for (player, _) in contenders(world) {
            let wonders = held.get(&player).copied().unwrap_or(0);
            if wonders >= WONDERS_TO_WIN && leader.is_none_or(|(most, _)| wonders > most) {
                leader = Some((wonders, player));
            }
        }
        if let Some((_, winner)) = leader {
            win_outright(world, winner);
        }
    } else if condition == VictoryCondition::Classic {
        // A land win above has already put everyone else out.
        if let Some(winner) = wonder_lead(world, now, rate) {
            win_outright(world, winner);
        }
    }

    // The last player standing wins.
    let mut sim_world = world.resource_mut::<SimWorld>();
    let entrants = sim_world
        .players
        .values()
        .filter(|s| s.capital.is_some())
        .count();
    let standing: Vec<u8> = sim_world
        .players
        .values()
        .filter(|s| s.capital.is_some() && s.playing())
        .map(|s| s.id.0)
        .collect();
    if entrants >= 2 && standing.len() == 1 {
        if let Some(state) = sim_world.players.get_mut(&standing[0]) {
            if state.status != PlayerStatus::Won {
                state.status = PlayerStatus::Won;
                // Neither race won it, whatever time was left.
                state.wins_at = None;
                state.classic = Default::default();
            }
        }
    }
}

/// A Classic clock runs only while the requirement holds. Keep an absolute
/// deadline while running and just the remaining time during a pause.
fn hold(clock: &mut HoldClock, qualifies: bool, now: u64, rate: u64) -> Option<u64> {
    *clock = match (*clock, qualifies) {
        (HoldClock::Idle, true) => HoldClock::Running(now + u64::from(CLASSIC_HOLD_SECONDS) * rate),
        (HoldClock::Running(end), false) => HoldClock::Paused(end.saturating_sub(now)),
        (HoldClock::Paused(left), true) => HoldClock::Running(now + left),
        (same, _) => same,
    };
    clock.ends()
}

/// A Classic wonder lead is over the strongest other empire still in play.
/// At most one empire can qualify. An empty seat or a solo match cannot.
fn wonder_lead(world: &mut World, now: u64, rate: u64) -> Option<PlayerId> {
    let active = contenders(world);
    if active.len() < 2 {
        return None;
    }
    let held = wonders_held_by(world);
    let count = |id| held.get(&id).copied().unwrap_or(0);
    let mut sim = world.resource_mut::<SimWorld>();
    let mut winner = None;
    for &(player, _) in &active {
        let ahead = active.iter().all(|&(other, _)| {
            player == other || count(player) >= count(other) + CLASSIC_WONDER_LEAD
        });
        let state = sim.get_player_mut(player).expect("a contender");
        let ends = hold(&mut state.classic.wonders, ahead, now, rate);
        if ends.is_some_and(|end| end <= now) {
            state.classic.land = HoldClock::Idle;
            state.wins_at = None;
            winner = Some(player);
        }
    }
    winner
}

/// Everyone's share of the settled land and whether it wins. Territory
/// starts over after a loss of the lead. Classic resumes the time left.
/// More than one can never hold enough at once: it is over half.
fn count_down(
    world: &mut World,
    held: &[u32],
    now: u64,
    rate: u64,
    condition: VictoryCondition,
) -> Option<PlayerId> {
    const { assert!(TERRITORY_WIN_PERMILLE > 500) };
    // Index 0 is the land that is nobody's.
    let settled = held.iter().skip(1).sum();
    let mut cities: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut towns = world.query_filtered::<&Owner, (
        With<TownCenter>,
        Without<UnderConstruction>,
        Without<Assimilating>,
    )>();
    for owner in towns.iter(world) {
        *cities.entry(owner.player_id).or_default() += 1;
    }
    let players = &mut world.resource_mut::<SimWorld>().players;
    let classic = condition == VictoryCondition::Classic;
    let earliest = u64::from(TERRITORY_EARLIEST_SECONDS) * rate;
    // Territory counts entrants. Classic resolves elimination first, so
    // its clocks can win only while a rival is still playing.
    let contested = players
        .values()
        .filter(|s| s.capital.is_some() && (!classic || s.status == PlayerStatus::Playing))
        .count()
        > 1;
    let mut winner = None;
    for state in players.values_mut() {
        state.settled_share = permille(held[usize::from(state.id.0)], settled);
        if state.status == PlayerStatus::Won {
            continue;
        }
        let holds = contested
            && state.status == PlayerStatus::Playing
            && state.capital.is_some()
            && state.settled_share >= TERRITORY_WIN_PERMILLE
            && cities
                .get(&state.id)
                .is_some_and(|n| *n >= TERRITORY_CITIES);
        state.wins_at = if classic {
            // The minimum is a floor on the win, not extra time to hold.
            hold(&mut state.classic.land, holds, now, rate).map(|end| end.max(earliest))
        } else {
            let ends = (now + u64::from(TERRITORY_HOLD_SECONDS) * rate).max(earliest);
            holds.then(|| state.wins_at.unwrap_or(ends))
        };
        if state.wins_at.is_some_and(|tick| tick <= now) {
            state.classic.wonders = HoldClock::Idle;
            winner = Some(state.id);
        }
    }
    winner
}

/// Players still in the match who began it with a capital, in id order,
/// with their capital.
fn contenders(world: &World) -> Vec<(PlayerId, EntityId)> {
    world
        .resource::<SimWorld>()
        .players
        .values()
        .filter(|s| s.status == PlayerStatus::Playing)
        .filter_map(|s| s.capital.map(|capital| (s.id, capital)))
        .collect()
}

/// `winner` has won the match outright: everyone else still in it is out,
/// and what they had goes to the winner.
fn win_outright(world: &mut World, winner: PlayerId) {
    for (player, _) in contenders(world) {
        if player != winner {
            defeat(world, player, winner);
        }
    }
    if let Some(state) = world.resource_mut::<SimWorld>().get_player_mut(winner) {
        state.status = PlayerStatus::Won;
    }
}

/// How many wonders each player holds: finished, and settled (a wonder
/// taken with a city counts once the city has assimilated), as their
/// bonuses count (`modifiers_system`).
fn wonders_held_by(world: &mut World) -> BTreeMap<PlayerId, u32> {
    let mut wonders = world.query_filtered::<&Owner, (
        With<Wonder>,
        Without<UnderConstruction>,
        Without<Assimilating>,
    )>();
    let mut held = BTreeMap::new();
    for owner in wonders.iter(world) {
        *held.entry(owner.player_id).or_insert(0) += 1;
    }
    held
}

/// Whether a city taken from `player` is still assimilating, so they may
/// yet take it back: under whoever took it, or, if it was their capital,
/// under anyone who has taken it since.
fn can_take_back(world: &mut World, player: PlayerId) -> bool {
    let capital = world
        .resource::<SimWorld>()
        .get_player(player)
        .and_then(|state| state.capital);
    let mut towns = world.query_filtered::<(&SimEntity, &Assimilating), With<TownCenter>>();
    towns
        .iter(world)
        .any(|(sim, a)| a.from == player || Some(sim.id) == capital)
}

fn holds_a_city(world: &mut World, player: PlayerId) -> bool {
    let mut towns =
        world.query_filtered::<&Owner, (With<TownCenter>, Without<UnderConstruction>)>();
    towns.iter(world).any(|owner| owner.player_id == player)
}

/// Put `player` out of the match: their cities, with what stands on their
/// land, go to `conqueror`, as does any finished wonder no city of theirs
/// still held (a finished wonder is never lost); everything else of theirs
/// is removed.
fn defeat(world: &mut World, player: PlayerId, conqueror: PlayerId) {
    if let Some(state) = world.resource_mut::<SimWorld>().get_player_mut(player) {
        if !state.playing() {
            return;
        }
        state.mark_defeated();
    }
    let mut towns = world.query_filtered::<
        (Entity, &SimEntity, &Owner),
        (With<TownCenter>, Without<UnderConstruction>),
    >();
    let mut cities: Vec<(EntityId, Entity)> = towns
        .iter(world)
        .filter(|(.., owner)| owner.player_id == player)
        .map(|(entity, sim, _)| (sim.id, entity))
        .collect();
    cities.sort_by_key(|(id, _)| *id);
    for (_, city) in cities {
        transfer_city(world, city, conqueror);
    }

    let ticks = ASSIMILATION_SECONDS * world.resource::<TickScheduler>().tick_rate.max(1);
    let mut wonders = world.query_filtered::<
        (Entity, &SimEntity, &Owner, &Building),
        (With<Wonder>, Without<UnderConstruction>),
    >();
    let mut stray: Vec<(EntityId, Entity, BuildingType)> = wonders
        .iter(world)
        .filter(|(_, _, owner, _)| owner.player_id == player)
        .map(|(entity, sim, _, building)| (sim.id, entity, building.building_type))
        .collect();
    stray.sort_by_key(|(id, ..)| *id);
    for (_, entity, kind) in stray {
        let mut e = world.entity_mut(entity);
        if let Some(mut owner) = e.get_mut::<Owner>() {
            owner.player_id = conqueror;
        }
        e.remove::<LastHit>();
        e.insert(Assimilating {
            ticks_left: ticks,
            from: player,
        });
        let population = world
            .resource::<GameData>()
            .building_defs
            .for_type(kind)
            .map_or(0, |def| def.population);
        if let Some(state) = world.resource_mut::<SimWorld>().get_player_mut(conqueror) {
            state.population_cap += population;
        }
    }

    let mut theirs =
        world.query_filtered::<(Entity, &SimEntity, &Owner), Or<(With<Unit>, With<Building>)>>();
    let mut remains: Vec<(EntityId, Entity)> = theirs
        .iter(world)
        .filter(|(.., owner)| owner.player_id == player)
        .map(|(entity, sim, _)| (sim.id, entity))
        .collect();
    remains.sort_by_key(|(id, _)| *id);
    for (id, entity) in remains {
        world.despawn(entity);
        world.resource_mut::<SimWorld>().unregister_entity(id);
    }
    if let Some(state) = world.resource_mut::<SimWorld>().get_player_mut(player) {
        state.population = 0;
        state.ordered.clear();
    }
}

/// `player` gives the match up (`GameCommand::Resign`).
pub(crate) fn resign(world: &mut World, player: PlayerId) {
    if let Some(state) = world.resource_mut::<SimWorld>().get_player_mut(player) {
        state.resigned |= state.playing();
    }
    vanish(world, player);
}

/// `player` is out of the match as if conquered, but with no conqueror, so
/// nobody inherits their empire. Everything of theirs is removed and their
/// land is free again, except a finished wonder, which the game never loses:
/// it goes to the rival whose finished town center is nearest (the lower id
/// on a tie), and settles in under them as a captured one does. With no
/// rival town center left it is removed with the rest.
fn vanish(world: &mut World, player: PlayerId) {
    if let Some(state) = world.resource_mut::<SimWorld>().get_player_mut(player) {
        if !state.playing() {
            return;
        }
        state.mark_defeated();
    }

    // Every rival's finished town center, to find each wonder's heir.
    let mut towns = world.query_filtered::<
        (&SimEntity, &SimPosition, &Owner),
        (With<TownCenter>, Without<UnderConstruction>),
    >();
    let mut rival_towns: Vec<(EntityId, f32, f32, PlayerId)> = towns
        .iter(world)
        .filter(|(.., owner)| owner.player_id != player)
        .map(|(sim, position, owner)| (sim.id, position.x, position.z, owner.player_id))
        .collect();
    rival_towns.sort_by_key(|(id, ..)| *id);
    let still_playing = |world: &World, rival: PlayerId| {
        world
            .resource::<SimWorld>()
            .get_player(rival)
            .is_some_and(|state| state.playing())
    };
    rival_towns.retain(|(.., owner)| still_playing(world, *owner));

    let ticks = ASSIMILATION_SECONDS * world.resource::<TickScheduler>().tick_rate.max(1);
    let mut wonders = world.query_filtered::<
        (Entity, &SimEntity, &SimPosition, &Owner, &Building),
        (With<Wonder>, Without<UnderConstruction>),
    >();
    let mut finished: Vec<(EntityId, Entity, f32, f32, BuildingType)> = wonders
        .iter(world)
        .filter(|(.., owner, _)| owner.player_id == player)
        .map(|(entity, sim, position, _, building)| {
            (
                sim.id,
                entity,
                position.x,
                position.z,
                building.building_type,
            )
        })
        .collect();
    finished.sort_by_key(|(id, ..)| *id);
    for (_, entity, x, z, kind) in finished {
        // Distances in squared tiles; the town's id breaks a tie, so the
        // order towns are visited in never decides.
        let heir = rival_towns
            .iter()
            .min_by(|a, b| {
                let far = |town: &(EntityId, f32, f32, PlayerId)| {
                    (town.1 - x) * (town.1 - x) + (town.2 - z) * (town.2 - z)
                };
                far(a).total_cmp(&far(b)).then(a.0.cmp(&b.0))
            })
            .map(|town| town.3);
        let Some(heir) = heir else {
            continue;
        };
        let mut e = world.entity_mut(entity);
        if let Some(mut owner) = e.get_mut::<Owner>() {
            owner.player_id = heir;
        }
        e.remove::<LastHit>();
        e.insert(Assimilating {
            ticks_left: ticks,
            from: player,
        });
        let population = world
            .resource::<GameData>()
            .building_defs
            .for_type(kind)
            .map_or(0, |def| def.population);
        if let Some(state) = world.resource_mut::<SimWorld>().get_player_mut(heir) {
            state.population_cap += population;
        }
    }

    let mut theirs =
        world.query_filtered::<(Entity, &SimEntity, &Owner), Or<(With<Unit>, With<Building>)>>();
    let mut remains: Vec<(EntityId, Entity)> = theirs
        .iter(world)
        .filter(|(.., owner)| owner.player_id == player)
        .map(|(entity, sim, _)| (sim.id, entity))
        .collect();
    remains.sort_by_key(|(id, _)| *id);
    for (id, entity) in remains {
        world.despawn(entity);
        world.resource_mut::<SimWorld>().unregister_entity(id);
    }
    if let Some(state) = world.resource_mut::<SimWorld>().get_player_mut(player) {
        state.population = 0;
        state.population_cap = 0;
        state.ordered.clear();
    }
}

/// `tiles` of `all`, in thousandths, rounded down.
fn permille(tiles: u32, all: u32) -> u32 {
    (u64::from(tiles) * 1000 / u64::from(all.max(1))) as u32
}

/// Who holds how much of the land. It follows from the borders and the map
/// alone, so it is no state, and is counted again only when one of them has
/// changed.
#[derive(Default)]
pub struct LandHeld {
    /// The map's digest.
    map: Option<u64>,
    /// How many tiles of land the map has.
    all: u32,
    borders: Vec<shared::Claim>,
    /// How many of them each player holds, by player id (the land that is
    /// nobody's at 0).
    held: Vec<u32>,
}

impl LandHeld {
    fn follow(&mut self, map: &shared::GameMap, territory: &shared::Territory) {
        let digest = Some(map.digest());
        let is_land = |x: i32, z: i32| map.is_land(x as f32, z as f32);
        if self.map != digest {
            let half = map.half();
            let tiles = (-half..=half).flat_map(|z| (-half..=half).map(move |x| (x, z)));
            self.all = tiles.filter(|&(x, z)| is_land(x, z)).count() as u32;
        } else if self.borders == territory.claims() {
            return;
        }
        self.map = digest;
        self.borders = territory.claims().to_vec();
        self.held = territory.tally(is_land);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_near_is_found_bucket_by_bucket_and_in_id_order() {
        let mut seed = 5u32;
        let mut next = |bound: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % bound
        };
        // Nobody, a few in one corner of the map, and many all over it.
        for (many, wide) in [(0u32, 1), (1, 400), (12, 30), (400, 500)] {
            let marks: Vec<Mark> = (0..many)
                .map(|i| Mark {
                    // Not in order, and with gaps between them.
                    id: EntityId(u64::from((i * 37) % many * 3 + 1)),
                    entity: Entity::PLACEHOLDER,
                    owner: PlayerId(1 + next(3) as u8),
                    x: next(wide * 10) as f32 / 10.0 - 250.0,
                    z: next(wide * 10) as f32 / 10.0 - 250.0,
                    radius: UNIT_RADIUS,
                    kind: MarkKind::Unit(UnitType::Archer),
                    tier: 1,
                    armor: 0,
                })
                .collect();
            let field = Field::new(marks.clone());
            for mark in &marks {
                let found = field.find(mark.id).map(|index| field.marks[index].entity);
                assert_eq!(found, Some(mark.entity));
                let index = field.find(mark.id).unwrap();
                assert_eq!(
                    (field.marks[index].x, field.marks[index].z),
                    (mark.x, mark.z)
                );
                assert_eq!(field.enemy(mark.id, mark.owner), None);
                assert_eq!(field.enemy(mark.id, PlayerId(9)), Some(index));
            }
            assert_eq!(field.find(EntityId(2)), None);
            for _ in 0..60 {
                let at = |n: u32| n as f32 / 7.0 - 270.0;
                let (at, span) = ((at(next(3800)), at(next(3800))), next(300) as f32 / 10.0);
                let (lo, hi) = (
                    bucket(at.0 - span, at.1 - span),
                    bucket(at.0 + span, at.1 + span),
                );
                let mut near: Vec<((i32, i32), EntityId)> = marks
                    .iter()
                    .map(|mark| (bucket(mark.x, mark.z), mark.id))
                    .filter(|((x, z), _)| (lo.0..=hi.0).contains(x) && (lo.1..=hi.1).contains(z))
                    .collect();
                near.sort();
                let near: Vec<EntityId> = near.into_iter().map(|(_, id)| id).collect();
                let found = field.around(at, span).map(|index| field.marks[index].id);
                assert_eq!(found.collect::<Vec<_>>(), near, "{at:?} {span}");
            }
        }
    }
}
