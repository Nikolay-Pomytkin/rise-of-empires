//! Snapshot deltas: what changed in the world from one tick to the next.
//!
//! Most of a world never changes: every tree and mountain peak is an
//! entity, and so is every idle unit. A client receives the whole world
//! once (a keyframe) and after that only the entities that differ from the
//! tick before. The connection is ordered and reliable, so a delta is
//! always against the snapshot the client already holds.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use shared::{EntityId, EntitySnapshot, PlayerSnapshot, WorldSnapshot};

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
    pub sim_digest: u64,
    /// `WorldSnapshot::compute_hash` of the snapshot this delta produces,
    /// on the ticks the sender chooses to include it. A receiver whose own
    /// hash differs has lost track of the world and should reconnect.
    pub hash: Option<u64>,
}

/// What turns `prev` into `next`. The hash is left out; see
/// [`SnapshotDelta::hash`].
pub fn diff(prev: &WorldSnapshot, next: &WorldSnapshot) -> SnapshotDelta {
    let before: HashMap<EntityId, &EntitySnapshot> = prev
        .entities
        .iter()
        .map(|entity| (entity.id, entity))
        .collect();

    let mut kept = 0usize;
    let mut changed = Vec::new();
    for entity in &next.entities {
        match before.get(&entity.id) {
            Some(old) => {
                kept += 1;
                if !same_entity(old, entity) {
                    changed.push(entity.clone());
                }
            }
            None => changed.push(entity.clone()),
        }
    }

    let mut removed = Vec::new();
    if kept < prev.entities.len() {
        let after: HashMap<EntityId, ()> =
            next.entities.iter().map(|entity| (entity.id, ())).collect();
        removed.extend(
            prev.entities
                .iter()
                .filter(|entity| !after.contains_key(&entity.id))
                .map(|entity| entity.id),
        );
    }

    SnapshotDelta {
        tick: next.tick,
        changed,
        removed,
        players: (prev.players != next.players).then(|| next.players.clone()),
        sim_digest: next.sim_digest,
        hash: None,
    }
}

/// Bring `snapshot` forward by one delta. Entities end up in id order,
/// which is the order the simulation writes them in.
pub fn apply(snapshot: &mut WorldSnapshot, delta: SnapshotDelta) {
    if !delta.removed.is_empty() {
        let gone: HashMap<EntityId, ()> = delta.removed.iter().map(|id| (*id, ())).collect();
        snapshot
            .entities
            .retain(|entity| !gone.contains_key(&entity.id));
    }

    if !delta.changed.is_empty() {
        let place: HashMap<EntityId, usize> = snapshot
            .entities
            .iter()
            .enumerate()
            .map(|(index, entity)| (entity.id, index))
            .collect();
        let mut added = false;
        for entity in delta.changed {
            match place.get(&entity.id) {
                Some(index) => snapshot.entities[*index] = entity,
                None => {
                    snapshot.entities.push(entity);
                    added = true;
                }
            }
        }
        if added {
            snapshot.entities.sort_by_key(|entity| entity.id);
        }
    }

    if let Some(players) = delta.players {
        snapshot.players = players;
    }
    snapshot.tick = delta.tick;
    snapshot.sim_digest = delta.sim_digest;
}

/// Whether two snapshots of an entity are the same on the wire.
///
/// Floats are compared by bit pattern, as the state hash does, so a value
/// that is not a number cannot make an unchanged entity look changed, and
/// a change from `0.0` to `-0.0` is not missed.
fn same_entity(a: &EntitySnapshot, b: &EntitySnapshot) -> bool {
    a.position.map(f32::to_bits) == b.position.map(f32::to_bits)
        && a.construction.map(f32::to_bits) == b.construction.map(f32::to_bits)
        && (a == b || crate::encode(a) == crate::encode(b))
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
        let (mut runtime, bases) = SimRuntime::start_match(20, 77, &two_humans_and_a_computer());
        runtime.capture_snapshot();
        let mut server = runtime.get_snapshot().expect("tick 0").clone();
        // The keyframe, as it arrives.
        let mut client: WorldSnapshot = crate::decode(&crate::encode(&server)).unwrap();
        assert_eq!(client.compute_hash(), server.compute_hash());

        let walker = bases[1].citizens[0];
        let (x, z) = bases[1].start;
        runtime.enqueue_commands(vec![StampedCommand::new(
            1,
            PlayerId(2),
            0,
            GameCommand::Move {
                entities: vec![walker],
                target_x: x - 8.0,
                target_z: z,
            },
        )]);

        let mut delta_bytes = 0usize;
        let mut keyframe_bytes = 0usize;
        for _ in 0..600 {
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

        assert_eq!(client.tick, 600);
        // Thirty seconds of play, with a computer opponent building a town.
        assert!(
            delta_bytes * 20 < keyframe_bytes,
            "deltas {delta_bytes} bytes, keyframes {keyframe_bytes} bytes"
        );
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
}
