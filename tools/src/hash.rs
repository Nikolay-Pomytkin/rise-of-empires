//! World state hashing for determinism validation

use shared::WorldSnapshot;

/// Compute a stable hash of a world snapshot
///
/// This hash is used to validate that two simulation runs with
/// identical inputs produce identical outputs.
pub fn compute_world_hash(snapshot: &WorldSnapshot) -> u64 {
    snapshot.compute_hash()
}

/// Compare two snapshots for equality (ignoring selection state)
pub fn snapshots_equal(a: &WorldSnapshot, b: &WorldSnapshot) -> bool {
    if a.tick != b.tick {
        return false;
    }

    if a.entities.len() != b.entities.len() {
        return false;
    }

    if a.players.len() != b.players.len() {
        return false;
    }

    // Compare entities
    for (ea, eb) in a.entities.iter().zip(b.entities.iter()) {
        if ea.id != eb.id {
            return false;
        }

        // Compare positions with tolerance
        const EPSILON: f32 = 0.0001;
        for i in 0..3 {
            if (ea.position[i] - eb.position[i]).abs() > EPSILON {
                return false;
            }
        }

        if ea.health != eb.health {
            return false;
        }

        if ea.resource_remaining != eb.resource_remaining {
            return false;
        }
    }

    // Compare players
    for (pa, pb) in a.players.iter().zip(b.players.iter()) {
        if pa.id != pb.id {
            return false;
        }
        if pa.resources != pb.resources {
            return false;
        }
        if pa.population != pb.population {
            return false;
        }
    }

    true
}
