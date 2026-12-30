//! Snapshot deltas: what changed in the world from one tick to the next.
//!
//! Most of a world doesn't change from one tick to the next: every building
//! and every idle unit is as it was. (Trees, mountain peaks and fish never
//! change at all, so they aren't in a snapshot: each side places them itself
//! from the match's seed.) A client receives the whole world once (a
//! keyframe) and after that only what differs from the tick before: a new
//! entity whole, and of any other entity or player the fields that changed.
//! The connection is ordered and reliable, so a delta is always against the
//! snapshot the client already holds.
//!
//! Twenty of these a second go to every player for as long as a match
//! lasts, and nearly all of them say that units walked on. So a set of
//! changes is written as a bit mask, which says what follows, and then only
//! that ([`sparse`]). An id is written as the step from the one before it,
//! and a place as the step from where the unit was ([`step`]). Someone
//! walking takes about seven bytes that way, where the whole entity takes
//! about forty.

mod sparse;

use serde::{Deserialize, Serialize};
use shared::{
    AgeId, AirBaseState, AirState, CitizenState, CombatState, EntityId, EntitySnapshot, EntityType,
    FishingState, GateUpgrade, MarketPrices, PlayerId, PlayerSnapshot, PlayerStatus,
    ProductionQueueState, RallyPoint, ResourceBundle, ResourceType, Stance, StandingOrders,
    TradeState, UnitType, WaitingOrders, WorkplaceState, WorldSnapshot,
};

use sparse::sparse;
pub use sparse::ById;

/// The difference between a snapshot and the one before it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotDelta {
    /// The tick of the snapshot this delta produces.
    pub tick: u64,
    /// Entities that are new, whole, in id order.
    pub added: Vec<EntitySnapshot>,
    /// What changed about entities that were there before.
    pub changed: ById<EntityChange>,
    /// Entities that no longer exist, in id order.
    pub removed: Vec<EntityId>,
    pub players: PlayerChanges,
    /// The market's prices, if any moved.
    pub market: Option<MarketPrices>,
    pub missiles: Option<shared::Missiles>,
    /// This tick's shots replace the last tick's, even when empty.
    pub naval_fire: Vec<shared::NavalShot>,
    /// The orders waiting of every unit whose list changed, whole, and empty
    /// for one that has none left. A unit walking from one of its orders to
    /// the next is in `changed` every tick, and here only when it starts on
    /// one.
    pub waiting: Vec<WaitingOrders>,
    /// At most ten sites. Sent only on pickup or discovery of an empty site.
    pub ruins: Option<Vec<shared::Ruin>>,
    pub sim_digest: u64,
    /// `WorldSnapshot::compute_hash` of the snapshot this delta produces,
    /// on the ticks the sender chooses to include it. A receiver whose own
    /// hash differs has lost track of the world and should reconnect.
    pub hash: Option<u64>,
}

/// What changed about the players.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PlayerChanges {
    /// What changed about each player something changed about.
    Each(Vec<(PlayerId, PlayerChange)>),
    /// Everyone, whole: there are other players than before.
    Whole(Vec<PlayerSnapshot>),
}

impl PlayerChanges {
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Each(changes) if changes.is_empty())
    }
}

sparse! {
    /// What changed about one entity: a field is `Some` if it has a new
    /// value. The first seven fit in a mask of one byte, so they are the
    /// ones that change most often.
    pub struct EntityChange {
        /// How far it went, along x and along z.
        moved: [i32; 2],
        combat: Option<CombatState>,
        health: Option<(u32, u32)>,
        citizen: Option<CitizenState>,
        /// Ticks left of what it is making, if nothing else changed about
        /// its queue.
        making: u32,
        construction: Option<f32>,
        facing: Option<[f32; 2]>,
        production_queue: Option<ProductionQueueState>,
        workplace: Option<WorkplaceState>,
        fishing: Option<FishingState>,
        assimilating: Option<u32>,
        /// Which way a squadron flies, if nothing changed about its flight
        /// but this and the next.
        heading: [f32; 2],
        /// Ticks left of what a squadron is about.
        ticks_left: u32,
        trade: Option<TradeState>,
        standing: Option<StandingOrders>,
        merchant: Option<shared::rares::MerchantState>,
        inside: Option<EntityId>,
        exploring: bool,
        vocation: Option<UnitType>,
        gate_upgrades: Vec<GateUpgrade>,
        air: Option<AirState>,
        air_base: Option<AirBaseState>,
        owner: Option<PlayerId>,
        entity_type: EntityType,
        selected_by: Vec<PlayerId>,
        height: f32,
    }
}

sparse! {
    /// What changed about one player: a field is `Some` if it has a new
    /// value.
    pub struct PlayerChange {
        /// How much more or less there is of each resource, in the order of
        /// `ResourceType::ALL`.
        resources: [i32; ResourceType::ALL.len()],
        income: ResourceBundle,
        population: u32,
        ordered: Vec<(UnitType, u32)>,
        land_share: u32,
        settled_share: u32,
        looted: ResourceBundle,
        population_cap: u32,
        current_age: AgeId,
        researched_techs: Vec<String>,
        storage: ResourceBundle,
        status: PlayerStatus,
        capital: Option<EntityId>,
        wins_at: Option<u64>,
        classic: shared::ClassicClocks,
        trade_roads: Vec<(EntityId, EntityId)>,
        ruler: Option<shared::Ruler>,
        rares: Vec<shared::rares::Rare>,
        goals: Vec<String>,
        resigned: bool,
    }
}

/// What turns `prev` into `next`. The hash is left out; see
/// [`SnapshotDelta::hash`].
///
/// Both snapshots hold their entities in id order, as the simulation writes
/// them, so one pass over the two finds what changed, came and went.
pub fn diff(prev: &WorldSnapshot, next: &WorldSnapshot) -> SnapshotDelta {
    let mut old = prev.entities.iter().peekable();
    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    for entity in &next.entities {
        while let Some(gone) = old.next_if(|before| before.id < entity.id) {
            removed.push(gone.id);
        }
        match old.next_if(|before| before.id == entity.id) {
            Some(before) => {
                let change = EntityChange::between(before, entity);
                if !change.is_empty() {
                    changed.push((entity.id, change));
                }
            }
            None => added.push(entity.clone()),
        }
    }
    removed.extend(old.map(|gone| gone.id));

    let same_players = prev.players.len() == next.players.len()
        && (prev.players.iter().zip(&next.players)).all(|(a, b)| a.id == b.id);
    let players = if same_players {
        let changes = (prev.players.iter().zip(&next.players))
            .map(|(a, b)| (b.id, PlayerChange::between(a, b)))
            .filter(|(_, change)| !change.is_empty());
        PlayerChanges::Each(changes.collect())
    } else {
        PlayerChanges::Whole(next.players.clone())
    };

    SnapshotDelta {
        tick: next.tick,
        added,
        changed: ById(changed),
        removed,
        players,
        market: (prev.market != next.market).then_some(next.market),
        ruins: (prev.ruins != next.ruins).then(|| next.ruins.clone()),
        missiles: (prev.missiles != next.missiles).then(|| next.missiles.clone()),
        naval_fire: next.naval_fire.clone(),
        waiting: waiting_changes(&prev.waiting, &next.waiting),
        sim_digest: next.sim_digest,
        hash: None,
    }
}

/// The lists in `next` that are new or differ, and an empty one for each
/// unit that has none any more. Both are in id order, and so is what comes
/// out.
fn waiting_changes(prev: &[WaitingOrders], next: &[WaitingOrders]) -> Vec<WaitingOrders> {
    let mut old = prev.iter().peekable();
    let mut changes = Vec::new();
    let done = |unit| WaitingOrders {
        unit,
        orders: Vec::new(),
    };
    for unit in next {
        while let Some(gone) = old.next_if(|before| before.unit < unit.unit) {
            changes.push(done(gone.unit));
        }
        match old.next_if(|before| before.unit == unit.unit) {
            Some(before) if before == unit => {}
            _ => changes.push(unit.clone()),
        }
    }
    changes.extend(old.map(|gone| done(gone.unit)));
    changes
}

/// Bring `snapshot` forward by one delta. Entities stay in id order, which
/// is the order the simulation writes them in.
pub fn apply(snapshot: &mut WorldSnapshot, delta: SnapshotDelta) {
    if !delta.removed.is_empty() {
        // In id order, as `diff` wrote them.
        snapshot
            .entities
            .retain(|entity| delta.removed.binary_search(&entity.id).is_err());
    }

    // Both are in id order, so each is found past the one before it. One
    // that isn't held is passed over: the two are out of step then, and the
    // next hash says so.
    let mut from = 0;
    for (id, change) in delta.changed.0 {
        match snapshot.entities[from..].binary_search_by_key(&id, |held| held.id) {
            Ok(at) => {
                change.apply(&mut snapshot.entities[from + at]);
                from += at + 1;
            }
            Err(at) => from += at,
        }
    }

    if !delta.added.is_empty() {
        let last = snapshot.entities.last().map(|entity| entity.id);
        let in_order = last.is_none_or(|last| delta.added[0].id > last);
        snapshot.entities.extend(delta.added);
        if !in_order {
            snapshot.entities.sort_by_key(|entity| entity.id);
        }
    }

    match delta.players {
        PlayerChanges::Whole(players) => snapshot.players = players,
        PlayerChanges::Each(changes) => {
            for (id, change) in changes {
                if let Some(player) = snapshot.players.iter_mut().find(|p| p.id == id) {
                    change.apply(player);
                }
            }
        }
    }
    if let Some(missiles) = delta.missiles {
        snapshot.missiles = missiles;
    }
    snapshot.naval_fire = delta.naval_fire;
    if let Some(market) = delta.market {
        snapshot.market = market;
    }
    if let Some(ruins) = delta.ruins {
        snapshot.ruins = ruins;
    }
    for unit in delta.waiting {
        let place = snapshot
            .waiting
            .binary_search_by_key(&unit.unit, |held| held.unit);
        match (place, unit.orders.is_empty()) {
            (Ok(index), true) => {
                snapshot.waiting.remove(index);
            }
            (Ok(index), false) => snapshot.waiting[index] = unit,
            (Err(_), true) => {}
            (Err(index), false) => snapshot.waiting.insert(index, unit),
        }
    }
    snapshot.tick = delta.tick;
    snapshot.sim_digest = delta.sim_digest;
}

/// How far it is from one float to another, counted in the floats between
/// them. Two places a unit passes in a tick are a few thousand apart, which
/// takes two or three bytes to write. [`stepped`] gives back exactly `to`,
/// bit for bit, whatever the two are.
fn step(from: f32, to: f32) -> i32 {
    to.to_bits().wrapping_sub(from.to_bits()) as i32
}

fn stepped(from: f32, by: i32) -> f32 {
    f32::from_bits(from.to_bits().wrapping_add(by as u32))
}

/// The new value of something, if it isn't the same as before.
fn unless<T: Clone>(same: bool, new: &T) -> Option<T> {
    (!same).then(|| new.clone())
}

fn set<T>(field: &mut T, new: Option<T>) {
    if let Some(new) = new {
        *field = new;
    }
}

impl EntityChange {
    /// What changed from `a` to `b`, two snapshots of one entity.
    ///
    /// Floats are compared by bit pattern, as the state hash does, so a
    /// value that is not a number cannot make an unchanged entity look
    /// changed, and a change from `0.0` to `-0.0` is not missed.
    ///
    /// Every field is named, so a field added to [`EntitySnapshot`] does not
    /// compile until it is carried here (and in [`Self::apply`]).
    fn between(a: &EntitySnapshot, b: &EntitySnapshot) -> Self {
        let EntitySnapshot {
            id: _,
            entity_type,
            position,
            owner,
            health,
            selected_by,
            citizen,
            production_queue,
            construction,
            workplace,
            fishing,
            inside,
            exploring,
            combat,
            assimilating,
            trade,
            facing,
            vocation,
            standing,
            merchant,
            gate_upgrades,
            air,
            air_base,
        } = a;
        let [x, y, z] = [0, 1, 2].map(|i| step(position[i], b.position[i]));
        let (old, new) = (production_queue.as_ref(), b.production_queue.as_ref());
        let making = still_making(old, new);
        let same_flight = same_flight(air.as_ref(), b.air.as_ref());
        // Both are there, or neither has a heading to tell of.
        let flights = air.zip(b.air).filter(|_| same_flight);
        Self {
            moved: (x != 0 || z != 0).then_some([x, z]),
            height: (y != 0).then_some(b.position[1]),
            making,
            production_queue: unless(
                making.is_some() || same_queue(old, new),
                &b.production_queue,
            ),
            citizen: unless(
                same_citizen(citizen.as_ref(), b.citizen.as_ref()),
                &b.citizen,
            ),
            construction: unless(
                construction.map(f32::to_bits) == b.construction.map(f32::to_bits),
                &b.construction,
            ),
            facing: unless(
                facing.map(|at| at.map(f32::to_bits)) == b.facing.map(|at| at.map(f32::to_bits)),
                &b.facing,
            ),
            standing: unless(
                standing.map(standing_bits) == b.standing.map(standing_bits),
                &b.standing,
            ),
            // No floats in these.
            entity_type: unless(*entity_type == b.entity_type, &b.entity_type),
            owner: unless(*owner == b.owner, &b.owner),
            health: unless(*health == b.health, &b.health),
            selected_by: unless(*selected_by == b.selected_by, &b.selected_by),
            workplace: unless(*workplace == b.workplace, &b.workplace),
            fishing: unless(*fishing == b.fishing, &b.fishing),
            inside: unless(*inside == b.inside, &b.inside),
            exploring: unless(*exploring == b.exploring, &b.exploring),
            combat: unless(*combat == b.combat, &b.combat),
            assimilating: unless(*assimilating == b.assimilating, &b.assimilating),
            trade: unless(*trade == b.trade, &b.trade),
            vocation: unless(*vocation == b.vocation, &b.vocation),
            merchant: unless(*merchant == b.merchant, &b.merchant),
            gate_upgrades: unless(*gate_upgrades == b.gate_upgrades, &b.gate_upgrades),
            air: unless(same_flight, &b.air),
            heading: flights.and_then(|(old, new)| {
                let same = old.heading.map(f32::to_bits) == new.heading.map(f32::to_bits);
                unless(same, &new.heading)
            }),
            ticks_left: flights
                .and_then(|(old, new)| unless(old.ticks_left == new.ticks_left, &new.ticks_left)),
            air_base: unless(
                air_base.map(air_base_bits) == b.air_base.map(air_base_bits),
                &b.air_base,
            ),
        }
    }

    fn apply(self, entity: &mut EntitySnapshot) {
        let Self {
            moved,
            combat,
            health,
            citizen,
            making,
            construction,
            facing,
            production_queue,
            workplace,
            fishing,
            assimilating,
            heading,
            ticks_left,
            trade,
            standing,
            merchant,
            inside,
            exploring,
            vocation,
            gate_upgrades,
            air,
            air_base,
            owner,
            entity_type,
            selected_by,
            height,
        } = self;
        if let Some([x, z]) = moved {
            entity.position[0] = stepped(entity.position[0], x);
            entity.position[2] = stepped(entity.position[2], z);
        }
        set(&mut entity.position[1], height);
        set(&mut entity.production_queue, production_queue);
        if let (Some(left), Some(queue)) = (making, &mut entity.production_queue) {
            if let Some(first) = queue.items.first_mut() {
                first.ticks_remaining = left;
            }
        }
        set(&mut entity.combat, combat);
        set(&mut entity.health, health);
        set(&mut entity.citizen, citizen);
        set(&mut entity.construction, construction);
        set(&mut entity.facing, facing);
        set(&mut entity.workplace, workplace);
        set(&mut entity.fishing, fishing);
        set(&mut entity.assimilating, assimilating);
        set(&mut entity.trade, trade);
        set(&mut entity.standing, standing);
        set(&mut entity.merchant, merchant);
        set(&mut entity.inside, inside);
        set(&mut entity.exploring, exploring);
        set(&mut entity.vocation, vocation);
        set(&mut entity.gate_upgrades, gate_upgrades);
        set(&mut entity.air, air);
        if let Some(air) = &mut entity.air {
            set(&mut air.heading, heading);
            set(&mut air.ticks_left, ticks_left);
        }
        set(&mut entity.air_base, air_base);
        set(&mut entity.owner, owner);
        set(&mut entity.entity_type, entity_type);
        set(&mut entity.selected_by, selected_by);
    }
}

impl PlayerChange {
    /// What changed from `a` to `b`, two snapshots of one player. Every
    /// field is named, as in [`EntityChange::between`].
    fn between(a: &PlayerSnapshot, b: &PlayerSnapshot) -> Self {
        let PlayerSnapshot {
            id: _,
            resources,
            population,
            population_cap,
            current_age,
            researched_techs,
            storage,
            income,
            ordered,
            status,
            capital,
            land_share,
            settled_share,
            wins_at,
            classic,
            trade_roads,
            ruler,
            rares,
            looted,
            goals,
            resigned,
        } = a;
        let more = ResourceType::ALL.map(|resource| {
            let (old, new) = (resources.get(resource), b.resources.get(resource));
            new.wrapping_sub(old) as i32
        });
        Self {
            resources: more.iter().any(|&more| more != 0).then_some(more),
            population: unless(*population == b.population, &b.population),
            population_cap: unless(*population_cap == b.population_cap, &b.population_cap),
            current_age: unless(*current_age == b.current_age, &b.current_age),
            researched_techs: unless(*researched_techs == b.researched_techs, &b.researched_techs),
            storage: unless(*storage == b.storage, &b.storage),
            income: unless(*income == b.income, &b.income),
            ordered: unless(*ordered == b.ordered, &b.ordered),
            status: unless(*status == b.status, &b.status),
            capital: unless(*capital == b.capital, &b.capital),
            land_share: unless(*land_share == b.land_share, &b.land_share),
            settled_share: unless(*settled_share == b.settled_share, &b.settled_share),
            wins_at: unless(*wins_at == b.wins_at, &b.wins_at),
            classic: unless(*classic == b.classic, &b.classic),
            trade_roads: unless(*trade_roads == b.trade_roads, &b.trade_roads),
            ruler: unless(*ruler == b.ruler, &b.ruler),
            rares: unless(*rares == b.rares, &b.rares),
            looted: unless(*looted == b.looted, &b.looted),
            goals: unless(*goals == b.goals, &b.goals),
            resigned: unless(*resigned == b.resigned, &b.resigned),
        }
    }

    fn apply(self, player: &mut PlayerSnapshot) {
        let Self {
            resources,
            income,
            population,
            ordered,
            land_share,
            settled_share,
            looted,
            population_cap,
            current_age,
            researched_techs,
            storage,
            status,
            capital,
            wins_at,
            classic,
            trade_roads,
            ruler,
            rares,
            goals,
            resigned,
        } = self;
        for (resource, more) in ResourceType::ALL
            .into_iter()
            .zip(resources.iter().flatten())
        {
            let now = player.resources.get(resource).wrapping_add(*more as u32);
            player.resources.set(resource, now);
        }
        set(&mut player.income, income);
        set(&mut player.population, population);
        set(&mut player.ordered, ordered);
        set(&mut player.land_share, land_share);
        set(&mut player.settled_share, settled_share);
        set(&mut player.looted, looted);
        set(&mut player.population_cap, population_cap);
        set(&mut player.current_age, current_age);
        set(&mut player.researched_techs, researched_techs);
        set(&mut player.storage, storage);
        set(&mut player.status, status);
        set(&mut player.capital, capital);
        set(&mut player.wins_at, wins_at);
        set(&mut player.classic, classic);
        set(&mut player.trade_roads, trade_roads);
        set(&mut player.ruler, ruler);
        set(&mut player.rares, rares);
        set(&mut player.goals, goals);
        set(&mut player.resigned, resigned);
    }
}

/// A soldier's standing orders with their floats as bit patterns.
fn standing_bits(standing: StandingOrders) -> (Stance, Option<[[u32; 2]; 2]>) {
    (
        standing.stance,
        standing
            .patrol
            .map(|ends| ends.map(|end| end.map(f32::to_bits))),
    )
}

fn same_citizen(a: Option<&CitizenState>, b: Option<&CitizenState>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let CitizenState {
                activity,
                building,
                facing,
            } = a;
            *activity == b.activity
                && *building == b.building
                && facing.map(|at| at.map(f32::to_bits)) == b.facing.map(|at| at.map(f32::to_bits))
        }
        _ => false,
    }
}

fn same_queue(a: Option<&ProductionQueueState>, b: Option<&ProductionQueueState>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let ProductionQueueState { items, rally } = a;
            *items == b.items && rally.map(rally_bits) == b.rally.map(rally_bits)
        }
        _ => false,
    }
}

/// Whether nothing changed about a squadron's flight but which way it heads
/// and the ticks left of what it is about.
fn same_flight(a: Option<&AirState>, b: Option<&AirState>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let AirState {
                base,
                phase,
                target,
                place,
                heading: _,
                ticks_left: _,
                laden,
            } = a;
            *base == b.base
                && *phase == b.phase
                && *target == b.target
                && place.map(|at| at.map(f32::to_bits)) == b.place.map(|at| at.map(f32::to_bits))
                && *laden == b.laden
        }
        _ => false,
    }
}

/// An air base with its floats as bit patterns.
fn air_base_bits(base: AirBaseState) -> (u32, Option<[u32; 2]>) {
    (base.squadrons, base.cover.map(|at| at.map(f32::to_bits)))
}

/// The ticks left of what a building is making, if the time that went by on
/// it is all that changed about the queue.
fn still_making(a: Option<&ProductionQueueState>, b: Option<&ProductionQueueState>) -> Option<u32> {
    let (a, b) = (a?, b?);
    let (old, new) = (a.items.first()?, b.items.first()?);
    let alike = old.ticks_remaining != new.ticks_remaining
        && old.total_ticks == new.total_ticks
        && old.kind == new.kind
        && a.items[1..] == b.items[1..]
        && a.rally.map(rally_bits) == b.rally.map(rally_bits);
    alike.then_some(new.ticks_remaining)
}

/// A rally point with its floats as bit patterns.
fn rally_bits(rally: RallyPoint) -> (Option<(u32, u32)>, Option<EntityId>) {
    match rally {
        RallyPoint::Ground { x, z } => (Some((x.to_bits(), z.to_bits())), None),
        RallyPoint::Building(id) => (None, Some(id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{AiDifficulty, GameCommand, PlayerId, SkirmishSetup, StampedCommand};
    use sim::SimRuntime;

    fn two_humans_and_a_computer() -> SkirmishSetup {
        SkirmishSetup {
            extra_humans: 1,
            ..SkirmishSetup::against_ai(1, AiDifficulty::Hard)
        }
    }

    /// The two are the same world, in every field and every bit.
    fn same(client: &WorldSnapshot, server: &WorldSnapshot) {
        let tick = server.tick;
        assert_eq!(client.compute_hash(), server.compute_hash(), "tick {tick}");
        assert_eq!(crate::encode(client), crate::encode(server), "tick {tick}");
    }

    /// What a client that holds `before` makes of the update that leads to
    /// `after`, and how many bytes it was.
    fn sent(before: &WorldSnapshot, after: &WorldSnapshot) -> (WorldSnapshot, usize) {
        let frame = crate::encode(&diff(before, after));
        let mut client = before.clone();
        apply(&mut client, crate::decode(&frame).unwrap());
        (client, frame.len())
    }

    fn a_world() -> WorldSnapshot {
        let (mut runtime, _) = SimRuntime::start_match(20, 5, &two_humans_and_a_computer());
        runtime.capture_snapshot();
        runtime.get_snapshot().expect("tick 0").clone()
    }

    #[test]
    fn naval_fire_survives_a_keyframe_and_delta_and_clears_the_next_tick() {
        let mut server = WorldSnapshot::new(42);
        let before = server.clone();
        for flak in [false, true] {
            server.naval_fire.push(shared::NavalShot {
                ship: EntityId(1),
                target: EntityId(if flak { 3 } else { 2 }),
                flak,
            });
        }
        let keyframe = crate::decode(&crate::encode(&server)).unwrap();
        same(&keyframe, &server);
        let (client, size) = sent(&before, &server);
        same(&client, &server);
        // Two one-byte ids and one gun per shot. No cost per idle unit.
        assert_eq!(size, sent(&before, &before).1 + 6);
        server.naval_fire[0].flak = true;
        assert_ne!(client.compute_hash(), server.compute_hash());
        server.tick += 1;
        server.naval_fire.clear();
        same(&sent(&client, &server).0, &server);
    }

    #[test]
    fn a_visit_changes_the_ruins_over_the_wire_once() {
        let (mut runtime, base) = SimRuntime::start_skirmish(
            20,
            7,
            &SkirmishSetup {
                map: shared::MapKind::Open,
                extra_humans: 1,
                ..Default::default()
            },
        );
        runtime.capture_snapshot();
        let before = runtime.get_snapshot().unwrap().clone();
        assert!(diff(&before, &before).ruins.is_none());
        let (target_x, target_z) = before.ruins[0].at();
        runtime.enqueue_for_next_tick(
            PlayerId(1),
            1,
            vec![GameCommand::Move {
                entities: vec![base.citizens[0]],
                target_x,
                target_z,
                facing: None,
            }],
        );
        for _ in 0..500 {
            runtime.step();
            if runtime.get_snapshot().unwrap().ruins[0].pickup.is_some() {
                break;
            }
        }
        let mut after = runtime.get_snapshot().unwrap().clone();
        assert_eq!(after.ruins[0].pickup.unwrap().player, PlayerId(1));
        let (client, _) = sent(&before, &after);
        same(&client, &after);
        runtime.step();
        assert!(diff(&client, runtime.get_snapshot().unwrap())
            .ruins
            .is_none());
        // Only the memory of the other seat changes.
        after.ruins[0].pickup.as_mut().unwrap().witnesses |= 2;
        assert_ne!(client.compute_hash(), after.compute_hash());
        same(&sent(&client, &after).0, &after);
        let keyframe = crate::decode(&crate::encode(&after)).unwrap();
        same(&keyframe, &after);
    }

    #[test]
    fn missile_orders_and_countdowns_travel_with_the_match() {
        use shared::{GameCommand, Silo, SiloState, Strike};
        let before = a_world();
        let mut after = before.clone();
        let (id, owner) = (EntityId(42), PlayerId(1));
        after.missiles.silos.push(Silo {
            id,
            owner,
            state: SiloState::Reloading { empty_at: 3000 },
        });
        after.missiles.strikes.push(Strike {
            silo: id,
            owner,
            target: (-9, 7),
            impact: 440,
        });
        after.missiles.fired = 3;
        assert_ne!(before.compute_hash(), after.compute_hash());
        assert_eq!(sent(&before, &after).0, after);
        assert_eq!(sent(&after, &before).0, before);
        let bytes = crate::encode(&GameCommand::LaunchMissile {
            silo: id,
            target: (-9, 7),
            confirm_final: true,
        });
        assert!(matches!(
            crate::decode::<GameCommand>(&bytes).unwrap(),
            GameCommand::LaunchMissile {
                target: (-9, 7),
                confirm_final: true,
                ..
            }
        ));
    }

    #[test]
    fn deltas_rebuild_the_servers_world() {
        // Open land, so player 2's citizens can walk to player 1's town.
        let setup = SkirmishSetup {
            map: shared::MapKind::Open,
            ..two_humans_and_a_computer()
        };
        let (mut runtime, bases) = SimRuntime::start_match(20, 77, &setup);
        runtime.capture_snapshot();
        let mut server = runtime.get_snapshot().expect("tick 0").clone();
        // The keyframe, as it arrives.
        let mut client: WorldSnapshot = crate::decode(&crate::encode(&server)).unwrap();
        assert_eq!(client.compute_hash(), server.compute_hash());

        let walker = bases[1].citizens[0];
        let (x, z) = bases[1].start;
        runtime.enqueue_commands(vec![
            StampedCommand::new(
                1,
                PlayerId(2),
                0,
                GameCommand::Move {
                    entities: vec![walker],
                    target_x: x - 8.0,
                    target_z: z,
                    facing: None,
                },
            ),
            // The rest go for player 1's town center, so fights are carried.
            StampedCommand::new(
                1,
                PlayerId(2),
                1,
                GameCommand::Attack {
                    entities: bases[1].citizens[1..].to_vec(),
                    target: bases[0].town_center,
                },
            ),
        ]);

        let mut delta_bytes = 0usize;
        let mut keyframe_bytes = 0usize;
        let mut changes = 0usize;
        // Include the march across the map and the first exchanges.
        const TICKS: u64 = 1600;
        for _ in 0..TICKS {
            runtime.step();
            let next = runtime.get_snapshot().expect("snapshot").clone();
            let delta = diff(&server, &next);
            changes += delta.changed.len();
            let frame = crate::encode(&delta);
            delta_bytes += frame.len();
            keyframe_bytes += crate::encode(&next).len();

            apply(&mut client, crate::decode(&frame).unwrap());
            same(&client, &next);
            server = next;
        }

        assert_eq!(client.tick, TICKS);
        let raided = client
            .entities
            .iter()
            .find(|e| e.id == bases[0].town_center)
            .and_then(|e| e.health)
            .expect("the town center");
        assert!(raided.0 < raided.1, "the raid reached it");
        // Eighty seconds of play, with a computer opponent building a town and a
        // raid under way: little stands still, and deltas are still a small
        // part of what whole snapshots would be. An entity that changed
        // takes some ten bytes, the tick's own numbers and the players
        // included.
        assert!(
            delta_bytes * 12 < keyframe_bytes && delta_bytes < changes * 16,
            "deltas {delta_bytes} bytes for {changes} changes, keyframes {keyframe_bytes} bytes"
        );
    }

    #[test]
    fn orders_waiting_travel_once_and_not_with_every_step() {
        let setup = SkirmishSetup {
            map: shared::MapKind::Open,
            ..two_humans_and_a_computer()
        };
        let (mut runtime, bases) = SimRuntime::start_match(20, 77, &setup);
        runtime.capture_snapshot();
        let mut server = runtime.get_snapshot().expect("tick 0").clone();
        let mut client = server.clone();
        let (x, z) = bases[1].start;
        let walkers = &bases[1].citizens;
        // Round the town, a leg at a time.
        let round = [(-9.0, 0.0), (0.0, -9.0), (9.0, 0.0), (0.0, 9.0)];
        for (sequence, (dx, dz)) in round.into_iter().enumerate() {
            let step = GameCommand::Move {
                entities: walkers.clone(),
                target_x: x + dx,
                target_z: z + dz,
                facing: None,
            };
            let order = step.queued();
            let stamped = StampedCommand::new(1, PlayerId(2), sequence as u64, order);
            runtime.enqueue_commands(vec![stamped]);
        }
        let (mut lists, mut most) = (0, 0);
        for _ in 0..1200 {
            runtime.step();
            let next = runtime.get_snapshot().expect("snapshot").clone();
            let delta = diff(&server, &next);
            lists += delta.waiting.len();
            most = most.max(next.waiting.len());
            apply(&mut client, crate::decode(&crate::encode(&delta)).unwrap());
            assert_eq!(client, next, "tick {}", next.tick);
            assert_eq!(client.compute_hash(), next.compute_hash());
            server = next;
        }
        // Everyone had the four of them, and has walked them all.
        assert_eq!(most, walkers.len());
        assert!(server.waiting.is_empty());
        // Sent as they were given, and as each was started on.
        assert_eq!(lists, walkers.len() * (1 + round.len()));
    }

    #[test]
    fn the_simulation_writes_entities_in_id_order() {
        let (mut runtime, _) = SimRuntime::start_match(20, 5, &two_humans_and_a_computer());
        for _ in 0..200 {
            runtime.step();
        }
        let snapshot = runtime.get_snapshot().expect("snapshot");
        assert!(snapshot
            .entities
            .windows(2)
            .all(|pair| pair[0].id < pair[1].id));
    }

    #[test]
    fn whatever_changes_of_a_flight_is_carried() {
        let (mut runtime, _) = SimRuntime::start_match(20, 5, &two_humans_and_a_computer());
        runtime.capture_snapshot();
        let mut before = runtime.get_snapshot().expect("tick 0").clone();
        let flight = AirState {
            base: Some(EntityId(1)),
            phase: shared::AirPhase::Raiding,
            target: Some(EntityId(9)),
            place: Some([4.0, 5.0]),
            heading: [1.0, 0.0],
            ticks_left: 0,
            laden: true,
        };
        let base = AirBaseState {
            squadrons: 3,
            cover: None,
        };
        before.entities[0].air_base = Some(base);
        before.entities[1].air = Some(flight);
        type Edit = fn(&mut WorldSnapshot);
        fn air(s: &mut WorldSnapshot) -> &mut AirState {
            s.entities[1].air.as_mut().unwrap()
        }
        let edits: [Edit; 10] = [
            |s| air(s).base = None,
            |s| air(s).phase = shared::AirPhase::Returning,
            |s| air(s).target = None,
            |s| air(s).place = Some([4.0, 5.5]),
            |s| air(s).heading = [0.0, 1.0],
            |s| air(s).ticks_left = 7,
            |s| air(s).laden = false,
            |s| s.entities[1].air = None,
            |s| s.entities[0].air_base.as_mut().unwrap().squadrons = 2,
            |s| s.entities[0].air_base.as_mut().unwrap().cover = Some([1.0, 2.0]),
        ];
        assert!(diff(&before, &before).changed.is_empty());
        for (i, edit) in edits.into_iter().enumerate() {
            let mut after = before.clone();
            edit(&mut after);
            let sent = crate::encode(&diff(&before, &after));
            let mut client = before.clone();
            apply(&mut client, crate::decode(&sent).unwrap());
            assert_eq!(client.compute_hash(), after.compute_hash(), "edit {i}");
            assert_ne!(client.compute_hash(), before.compute_hash(), "edit {i}");
        }
    }

    #[test]
    fn a_town_bell_walk_entry_and_release_are_carried() {
        let (mut runtime, bases) = SimRuntime::start_match(20, 5, &two_humans_and_a_computer());
        runtime.capture_snapshot();
        let mut client = runtime.get_snapshot().unwrap().clone();
        let city = bases[0].town_center;
        runtime.enqueue_commands(vec![
            StampedCommand::new(1, PlayerId(1), 1, GameCommand::TownBell { city }),
            StampedCommand::new(60, PlayerId(1), 2, GameCommand::AllClear { city }),
        ]);
        let mut stages = Vec::new();
        for _ in 0..60 {
            runtime.step();
            let server = runtime.get_snapshot().unwrap();
            client = sent(&client, server).0;
            same(&client, server);
            let citizen = client
                .entities
                .iter()
                .find(|e| e.id == bases[0].citizens[0])
                .unwrap();
            stages.push(citizen.citizen.as_ref().unwrap().activity);
        }
        stages.dedup();
        use shared::CitizenActivity::*;
        assert_eq!(stages, [ToShelter, Sheltered, Idle]);
    }

    #[test]
    fn removed_and_added_entities_are_carried() {
        let (mut runtime, _) = SimRuntime::start_match(20, 5, &two_humans_and_a_computer());
        runtime.capture_snapshot();
        let full = runtime.get_snapshot().expect("tick 0").clone();

        let mut fewer = full.clone();
        let dropped = fewer.entities.remove(3);
        let last = fewer.entities.pop().expect("entities");

        let there = diff(&full, &fewer);
        assert_eq!(there.removed, vec![dropped.id, last.id]);
        assert!(there.added.is_empty() && there.changed.is_empty());
        assert!(there.players.is_empty());

        let back = diff(&fewer, &full);
        assert_eq!(back.added.len(), 2);
        assert!(back.changed.is_empty() && back.removed.is_empty());
        let mut rebuilt = fewer.clone();
        apply(&mut rebuilt, back);
        assert_eq!(rebuilt.compute_hash(), full.compute_hash());
    }

    #[test]
    fn the_hash_and_wire_distinguish_the_two_warship_lines() {
        use shared::{EntityType, UnitType};

        let (mut runtime, _) = SimRuntime::start_match(20, 5, &two_humans_and_a_computer());
        runtime.capture_snapshot();
        let mut client = runtime.get_snapshot().expect("tick 0").clone();
        // Hold everything but the unit type fixed, even the tick and health.
        client.entities[0].entity_type = EntityType::Unit(UnitType::Warship);
        let mut server = client.clone();
        server.entities[0].entity_type = EntityType::Unit(UnitType::HeavyWarship);
        assert_ne!(client.compute_hash(), server.compute_hash());

        let frame = crate::encode(&diff(&client, &server));
        apply(&mut client, crate::decode(&frame).unwrap());
        assert_eq!(client.compute_hash(), server.compute_hash());
    }

    #[test]
    fn a_change_of_sign_on_zero_is_carried() {
        let (mut runtime, _) = SimRuntime::start_match(20, 5, &two_humans_and_a_computer());
        runtime.capture_snapshot();
        let mut before = runtime.get_snapshot().expect("tick 0").clone();
        // Give two entities a facing and a rally point at zero. The state
        // hash tells 0.0 from -0.0, so a delta has to as well.
        before.entities[0].citizen = Some(CitizenState {
            activity: shared::CitizenActivity::Working,
            building: None,
            facing: Some([0.0, 0.0]),
        });
        before.entities[1].production_queue = Some(ProductionQueueState {
            items: Vec::new(),
            rally: Some(RallyPoint::Ground { x: 0.0, z: 0.0 }),
        });
        assert!(diff(&before, &before).changed.is_empty());

        let mut after = before.clone();
        after.entities[0].citizen.as_mut().unwrap().facing = Some([0.0, -0.0]);
        after.entities[1].production_queue.as_mut().unwrap().rally =
            Some(RallyPoint::Ground { x: -0.0, z: 0.0 });
        assert_ne!(before.compute_hash(), after.compute_hash());

        let delta = diff(&before, &after);
        let ids: Vec<EntityId> = delta.changed.ids().collect();
        assert_eq!(ids, vec![before.entities[0].id, before.entities[1].id]);
        let mut rebuilt = before.clone();
        apply(&mut rebuilt, delta);
        assert_eq!(rebuilt.compute_hash(), after.compute_hash());
    }

    #[test]
    fn a_new_stance_and_a_patrol_are_carried() {
        let (mut runtime, _) = SimRuntime::start_match(20, 5, &two_humans_and_a_computer());
        runtime.capture_snapshot();
        let mut before = runtime.get_snapshot().expect("tick 0").clone();
        before.entities[0].standing = Some(StandingOrders {
            stance: Stance::Defensive,
            patrol: None,
        });
        before.entities[1].standing = Some(StandingOrders {
            stance: Stance::Aggressive,
            patrol: Some([[1.0, 2.0], [0.0, 4.0]]),
        });
        assert!(diff(&before, &before).changed.is_empty());

        // One takes another stance, and the other's patrol gets a new end
        // (zero and minus zero are different ends to the state hash).
        let mut after = before.clone();
        after.entities[0].standing.as_mut().unwrap().stance = Stance::HoldGround;
        after.entities[1].standing.as_mut().unwrap().patrol = Some([[1.0, 2.0], [-0.0, 4.0]]);
        assert_ne!(before.compute_hash(), after.compute_hash());

        let delta = diff(&before, &after);
        let ids: Vec<EntityId> = delta.changed.ids().collect();
        assert_eq!(ids, vec![before.entities[0].id, before.entities[1].id]);
        let mut rebuilt = before.clone();
        apply(&mut rebuilt, delta);
        assert_eq!(rebuilt.compute_hash(), after.compute_hash());
    }

    /// One change to an entity, and the most bytes it may take beside an
    /// update that says nothing.
    type Change<T> = (usize, fn(&mut T));

    #[test]
    fn every_change_to_an_entity_is_carried_and_small() {
        let changes: Vec<Change<EntitySnapshot>> = vec![
            // Where most of a match's updates go: someone walked on.
            (8, |e| e.position[0] += 0.12),
            (8, |e| e.position[2] -= 0.07),
            (9, |e| e.position[1] = 1.5),
            (9, |e| {
                e.combat = Some(CombatState {
                    target: EntityId(4321),
                    strikes: 12,
                    in_range: true,
                })
            }),
            (6, |e| e.health = Some((99, 100))),
            (5, |e| e.health = None),
            (16, |e| {
                e.citizen = Some(CitizenState {
                    activity: shared::CitizenActivity::Working,
                    building: Some(EntityId(300)),
                    facing: Some([12.5, -3.25]),
                })
            }),
            (8, |e| e.construction = Some(0.25)),
            (12, |e| e.facing = Some([0.6, 0.8])),
            (40, |e| {
                e.workplace = Some(shared::WorkplaceState {
                    resource: ResourceType::Wood,
                    workers: 3,
                    slots: 5,
                    city_boost: 20,
                    nodes: vec![EntityId(7), EntityId(9)],
                })
            }),
            (9, |e| {
                e.fishing = Some(shared::FishingState {
                    node: EntityId(88),
                    casting: true,
                })
            }),
            (8, |e| e.assimilating = Some(1200)),
            (12, |e| {
                e.trade = Some(shared::TradeState {
                    home: EntityId(3),
                    away: EntityId(4),
                    heading_away: false,
                })
            }),
            (26, |e| {
                e.standing = Some(StandingOrders {
                    stance: Stance::HoldGround,
                    patrol: Some([[1.0, 2.0], [-0.0, 4.0]]),
                })
            }),
            (9, |e| {
                e.merchant = Some(shared::rares::MerchantState {
                    site: EntityId(61),
                    deployed: true,
                })
            }),
            (8, |e| e.inside = Some(EntityId(5))),
            (8, |e| e.exploring = !e.exploring),
            (8, |e| e.vocation = Some(UnitType::Scholar)),
            (8, |e| e.gate_upgrades.push(GateUpgrade::ALL[0])),
            (8, |e| e.owner = Some(PlayerId(3))),
            (8, |e| e.entity_type = EntityType::Unit(UnitType::Trebuchet)),
            (8, |e| e.selected_by.push(PlayerId(2))),
            (40, |e| {
                e.production_queue = Some(ProductionQueueState {
                    items: vec![item(200), item(240)],
                    rally: Some(RallyPoint::Ground { x: 0.0, z: -0.0 }),
                })
            }),
        ];
        let mut before = a_world();
        before.entities[2].health = Some((100, 100));
        let (_, nothing) = sent(&before, &before);
        for (i, (most, change)) in changes.iter().enumerate() {
            let mut after = before.clone();
            change(&mut after.entities[2]);
            let delta = diff(&before, &after);
            assert_eq!(delta.changed.len(), 1, "change {i}");
            let (client, bytes) = sent(&before, &after);
            same(&client, &after);
            assert!(
                bytes - nothing <= *most,
                "change {i}: {} bytes",
                bytes - nothing
            );
            // And back again.
            same(&sent(&after, &before).0, &before);
        }

        // All of them at once.
        let mut after = before.clone();
        for (_, change) in &changes {
            change(&mut after.entities[2]);
        }
        same(&sent(&before, &after).0, &after);
        same(&sent(&after, &before).0, &before);
    }

    fn item(ticks_remaining: u32) -> shared::QueueItem {
        shared::QueueItem {
            kind: shared::QueueKind::Unit(UnitType::Archer),
            ticks_remaining,
            total_ticks: 240,
        }
    }

    #[test]
    fn a_building_at_work_sends_only_the_ticks_left() {
        let mut before = a_world();
        let queue = |items| Some(ProductionQueueState { items, rally: None });
        before.entities[1].production_queue = queue(vec![item(200), item(240)]);
        let (_, nothing) = sent(&before, &before);
        let mut after = before.clone();
        after.entities[1].production_queue = queue(vec![item(199), item(240)]);
        let (client, bytes) = sent(&before, &after);
        same(&client, &after);
        assert!(bytes - nothing <= 5, "{} bytes", bytes - nothing);

        // One is done and the next begins, one is cancelled, one more is
        // ordered, and the second in line changes under the first.
        for items in [
            vec![item(240)],
            vec![],
            vec![item(199), item(240), item(240)],
            vec![item(199), item(100)],
        ] {
            let mut after = before.clone();
            after.entities[1].production_queue = queue(items);
            same(&sent(&before, &after).0, &after);
            same(&sent(&after, &before).0, &before);
        }
    }

    #[test]
    fn a_flight_sends_only_where_it_is_and_which_way_it_heads() {
        let mut before = a_world();
        before.entities[2].air = Some(AirState {
            base: Some(EntityId(300)),
            phase: shared::AirPhase::Covering,
            target: Some(EntityId(4321)),
            place: Some([40.5, -51.25]),
            heading: [0.6, 0.8],
            ticks_left: 700,
            laden: true,
        });
        let (_, nothing) = sent(&before, &before);
        let flies_on = |e: &mut EntitySnapshot| {
            e.position[0] += 0.39;
            e.position[2] += 0.52;
        };
        // Straight on, on a turn, and round and round over a place.
        let changes: Vec<Change<EntitySnapshot>> = vec![
            (8, |_| {}),
            (17, |e| e.air.as_mut().unwrap().heading = [0.8, 0.6]),
            (19, |e| {
                let air = e.air.as_mut().unwrap();
                (air.heading, air.ticks_left) = ([0.8, 0.6], 699);
            }),
        ];
        for (i, (most, change)) in changes.iter().enumerate() {
            let mut after = before.clone();
            flies_on(&mut after.entities[2]);
            change(&mut after.entities[2]);
            let (client, bytes) = sent(&before, &after);
            same(&client, &after);
            let bytes = bytes - nothing;
            assert!(bytes <= *most, "change {i}: {bytes} bytes");
        }
    }

    #[test]
    fn project_orders_and_completed_research_reach_the_other_end() {
        let data = sim::GameData::embedded();
        let tree = &data.tech_tree;
        let mut before = a_world();
        before.players[0].current_age = AgeId::new("information_age");
        before.players[0].researched_techs = tree
            .techs
            .iter()
            .filter(|t| t.library_level())
            .map(|t| t.id.clone())
            .collect();
        for tech in tree.techs.iter().filter(|t| t.project().is_some()) {
            let message = crate::ClientMessage::Command(GameCommand::ResearchTech {
                building: EntityId(42),
                tech_id: shared::TechId::new(&tech.id),
            });
            let order: crate::ClientMessage = crate::decode(&crate::encode(&message)).unwrap();
            let crate::ClientMessage::Command(GameCommand::ResearchTech { tech_id, .. }) = order
            else {
                panic!("missing project")
            };
            let mut after = before.clone();
            after.players[0].researched_techs.push(tech_id.0);
            let (client, _) = sent(&before, &after);
            same(&client, &after);
            let mods = sim::Modifiers::of_snapshot(&client.players[0], &client.entities, &data);
            assert!(mods.has_project(tech.project().unwrap()));
            before = after;
        }
    }

    #[test]
    fn every_change_to_a_player_is_carried_and_small() {
        let changes: Vec<Change<PlayerSnapshot>> = vec![
            // Someone brought food home and gold was spent.
            (12, |p| {
                p.resources.food += 10;
                p.resources.gold = p.resources.gold.wrapping_sub(1);
            }),
            (6, |p| p.population += 1),
            (6, |p| p.population_cap += 10),
            (24, |p| p.current_age = AgeId("classical_age".to_owned())),
            (24, |p| p.researched_techs.push("military_1".to_owned())),
            (16, |p| p.storage.oil += 100),
            (16, |p| p.income.wood += 50),
            (12, |p| p.ordered.push((UnitType::Archer, 3))),
            (6, |p| p.status = PlayerStatus::Defeated),
            (8, |p| p.capital = Some(EntityId(9))),
            (6, |p| p.land_share += 5),
            (6, |p| p.settled_share += 5),
            (8, |p| p.wins_at = Some(24_000)),
            (16, |p| {
                p.classic.land = shared::HoldClock::Running(12000);
                p.classic.wonders = shared::HoldClock::Paused(3400);
            }),
            (9, |p| p.trade_roads.push((EntityId(3), EntityId(4)))),
            (6, |p| p.rares.push(shared::rares::Rare::ALL[0])),
            (16, |p| p.looted.gold += 7),
            (24, |p| p.goals.push("first_city".to_owned())),
            (6, |p| p.resigned = true),
            (5, |p| p.ruler = None),
        ];
        let mut before = a_world();
        before.players[1].ruler = Some(shared::Ruler {
            empire: shared::EmpireId("british".to_owned()),
            leader: shared::LeaderId("victoria".to_owned()),
        });
        let (_, nothing) = sent(&before, &before);
        for (i, (most, change)) in changes.iter().enumerate() {
            let mut after = before.clone();
            change(&mut after.players[1]);
            let (client, bytes) = sent(&before, &after);
            same(&client, &after);
            assert!(bytes > nothing, "change {i} is sent");
            assert!(
                bytes - nothing <= *most,
                "change {i}: {} bytes",
                bytes - nothing
            );
            same(&sent(&after, &before).0, &before);
        }

        // Someone less is someone else in every place after them.
        let mut after = before.clone();
        after.players.remove(0);
        same(&sent(&before, &after).0, &after);
        same(&sent(&after, &before).0, &before);
    }

    #[test]
    fn a_step_leads_to_the_very_same_number() {
        let places = [
            0.0,
            -0.0,
            1e-30,
            0.1,
            12.375,
            255.999,
            -3.5,
            f32::MAX,
            f32::INFINITY,
            f32::NAN,
        ];
        for from in places {
            for to in places {
                assert_eq!(stepped(from, step(from, to)).to_bits(), to.to_bits());
            }
        }
        // A tick's walk is a small step.
        assert!(step(180.25, 180.37).unsigned_abs() < 1 << 13);
    }

    #[test]
    fn a_change_that_makes_no_sense_is_refused() {
        // A mask with a bit no field has, a frame that ends after its mask,
        // and more changes than the frame holds.
        assert!(crate::decode::<EntityChange>(&crate::encode(&(1u32 << 30))).is_err());
        assert!(crate::decode::<EntityChange>(&crate::encode(&1u32)).is_err());
        assert!(crate::decode::<ById<EntityChange>>(&crate::encode(&u32::MAX)).is_err());
        // An entity that isn't held is passed over, and the rest is applied.
        let before = a_world();
        let mut after = before.clone();
        for entity in &mut after.entities[1..4] {
            entity.health = Some((1, 2));
        }
        let mut client = before.clone();
        client.entities.remove(2);
        apply(&mut client, diff(&before, &after));
        after.entities.remove(2);
        assert_eq!(
            crate::encode(&client.entities),
            crate::encode(&after.entities)
        );
    }
}
