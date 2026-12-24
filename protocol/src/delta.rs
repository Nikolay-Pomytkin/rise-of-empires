//! Snapshot deltas: what changed in the world from one tick to the next.
//!
//! Most of a world doesn't change from one tick to the next: every building
//! and every idle unit is as it was. (Trees, mountain peaks and fish never
//! change at all, so they aren't in a snapshot: each side places them itself
//! from the match's seed.) A client receives the whole world once (a
//! keyframe) and after that only the entities that differ from the tick
//! before. The connection is ordered and reliable, so a delta is always
//! against the snapshot the client already holds.

use serde::{Deserialize, Serialize};
use shared::{
    CitizenState, EntityId, EntitySnapshot, MarketPrices, PlayerSnapshot, ProductionQueueState,
    RallyPoint, Stance, StandingOrders, WaitingOrders, WorldSnapshot,
};

/// The difference between a snapshot and the one before it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotDelta {
    /// The tick of the snapshot this delta produces.
    pub tick: u64,
    /// Entities that are new or differ in any field, whole.
    pub changed: Vec<EntitySnapshot>,
    /// Entities that no longer exist.
    pub removed: Vec<EntityId>,
    /// Every player's state, if any of it changed.
    pub players: Option<Vec<PlayerSnapshot>>,
    /// The market's prices, if any moved.
    pub market: Option<MarketPrices>,
    /// The orders waiting of every unit whose list changed, whole, and empty
    /// for one that has none left. A unit walking from one of its orders to
    /// the next is in `changed` every tick, and here only when it starts on
    /// one.
    pub waiting: Vec<WaitingOrders>,
    pub sim_digest: u64,
    /// `WorldSnapshot::compute_hash` of the snapshot this delta produces,
    /// on the ticks the sender chooses to include it. A receiver whose own
    /// hash differs has lost track of the world and should reconnect.
    pub hash: Option<u64>,
}

/// What turns `prev` into `next`. The hash is left out; see
/// [`SnapshotDelta::hash`].
///
/// Both snapshots hold their entities in id order, as the simulation writes
/// them, so one pass over the two finds what changed, came and went.
pub fn diff(prev: &WorldSnapshot, next: &WorldSnapshot) -> SnapshotDelta {
    let mut old = prev.entities.iter().peekable();
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    for entity in &next.entities {
        while let Some(gone) = old.next_if(|before| before.id < entity.id) {
            removed.push(gone.id);
        }
        match old.next_if(|before| before.id == entity.id) {
            Some(before) if same_entity(before, entity) => {}
            _ => changed.push(entity.clone()),
        }
    }
    removed.extend(old.map(|gone| gone.id));

    SnapshotDelta {
        tick: next.tick,
        changed,
        removed,
        players: (prev.players != next.players).then(|| next.players.clone()),
        market: (prev.market != next.market).then_some(next.market),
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

    // New entities go on the end, past what is searched, and are sorted in
    // afterwards.
    let known = snapshot.entities.len();
    for entity in delta.changed {
        match snapshot.entities[..known].binary_search_by_key(&entity.id, |held| held.id) {
            Ok(index) => snapshot.entities[index] = entity,
            Err(_) => snapshot.entities.push(entity),
        }
    }
    if snapshot.entities.len() > known {
        snapshot.entities.sort_by_key(|entity| entity.id);
    }

    if let Some(players) = delta.players {
        snapshot.players = players;
    }
    if let Some(market) = delta.market {
        snapshot.market = market;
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

/// Whether two snapshots of an entity are the same on the wire.
///
/// Floats are compared by bit pattern, as the state hash does, so a value
/// that is not a number cannot make an unchanged entity look changed, and
/// a change from `0.0` to `-0.0` is not missed.
///
/// Every field is named, so a field added to [`EntitySnapshot`] does not
/// compile until it is compared here.
fn same_entity(a: &EntitySnapshot, b: &EntitySnapshot) -> bool {
    let EntitySnapshot {
        id,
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
    } = a;
    *id == b.id
        && *entity_type == b.entity_type
        && position.map(f32::to_bits) == b.position.map(f32::to_bits)
        && *owner == b.owner
        && *health == b.health
        && *selected_by == b.selected_by
        && same_citizen(citizen.as_ref(), b.citizen.as_ref())
        && same_queue(production_queue.as_ref(), b.production_queue.as_ref())
        && construction.map(f32::to_bits) == b.construction.map(f32::to_bits)
        // No floats in these.
        && *workplace == b.workplace
        && *fishing == b.fishing
        && *inside == b.inside
        && *exploring == b.exploring
        && *combat == b.combat
        && *assimilating == b.assimilating
        && *trade == b.trade
        && *vocation == b.vocation
        && facing.map(|f| f.map(f32::to_bits)) == b.facing.map(|f| f.map(f32::to_bits))
        && standing.map(standing_bits) == b.standing.map(standing_bits)
        && *merchant == b.merchant
        && *gate_upgrades == b.gate_upgrades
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
        // Include the march across the map and the first exchanges.
        const TICKS: u64 = 1600;
        for _ in 0..TICKS {
            runtime.step();
            let next = runtime.get_snapshot().expect("snapshot").clone();
            let frame = crate::encode(&diff(&server, &next));
            delta_bytes += frame.len();
            keyframe_bytes += crate::encode(&next).len();

            apply(&mut client, crate::decode(&frame).unwrap());
            assert_eq!(
                client.compute_hash(),
                next.compute_hash(),
                "tick {}",
                next.tick
            );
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
        // raid under way: little stands still, and deltas are still well
        // under a third of what whole snapshots would be.
        assert!(
            delta_bytes * 3 < keyframe_bytes,
            "deltas {delta_bytes} bytes, keyframes {keyframe_bytes} bytes"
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
    fn removed_and_added_entities_are_carried() {
        let (mut runtime, _) = SimRuntime::start_match(20, 5, &two_humans_and_a_computer());
        runtime.capture_snapshot();
        let full = runtime.get_snapshot().expect("tick 0").clone();

        let mut fewer = full.clone();
        let dropped = fewer.entities.remove(3);
        let last = fewer.entities.pop().expect("entities");

        let there = diff(&full, &fewer);
        assert_eq!(there.removed, vec![dropped.id, last.id]);
        assert!(there.changed.is_empty());
        assert!(there.players.is_none());

        let back = diff(&fewer, &full);
        assert_eq!(back.changed.len(), 2);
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
        let ids: Vec<EntityId> = delta.changed.iter().map(|entity| entity.id).collect();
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
        let ids: Vec<EntityId> = delta.changed.iter().map(|entity| entity.id).collect();
        assert_eq!(ids, vec![before.entities[0].id, before.entities[1].id]);
        let mut rebuilt = before.clone();
        apply(&mut rebuilt, delta);
        assert_eq!(rebuilt.compute_hash(), after.compute_hash());
    }
}
