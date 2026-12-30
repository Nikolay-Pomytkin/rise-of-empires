//! A frame can step through several snapshots. Keep the actual volleys
//! until the hulls and projectiles have both seen them.

use shared::{EntitySnapshot, WorldSnapshot};

#[cfg(test)]
mod tests;

pub(crate) struct Volley {
    pub tick: u64,
    pub ship: EntitySnapshot,
    pub target: EntitySnapshot,
    pub flak: bool,
}

#[derive(Default)]
pub(crate) struct Fire(Vec<Volley>);

impl Fire {
    pub fn iter(&self) -> impl Iterator<Item = &Volley> {
        self.0.iter()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn observe(&mut self, now: &WorldSnapshot, previous: Option<&WorldSnapshot>) {
        if now.naval_fire.is_empty() || self.0.last().is_some_and(|v| v.tick >= now.tick) {
            return;
        }
        let Some(before) = previous.filter(|p| p.tick < now.tick) else {
            return;
        };
        // A fatal shot can take either end out of this very snapshot.
        let find = |id| {
            crate::presentation::entity_of(now, id)
                .or_else(|| crate::presentation::entity_of(before, id))
                .filter(|e| e.inside.is_none())
        };
        for shot in &now.naval_fire {
            if let (Some(ship), Some(target)) = (find(shot.ship), find(shot.target)) {
                self.0.push(Volley {
                    tick: now.tick,
                    ship: ship.clone(),
                    target: target.clone(),
                    flak: shot.flak,
                });
            }
        }
    }
}
