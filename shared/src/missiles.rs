//! The match shares a launch allowance. All deadlines use simulation ticks.

use crate::{EntityId, PlayerId, ResourceBundle, StateHasher};
use serde::{Deserialize, Serialize};

pub const MISSILE_COST: ResourceBundle = ResourceBundle {
    gold: 500,
    knowledge: 300,
    oil: 250,
    ..ResourceBundle::ZERO
};
pub const PREPARE_SECONDS: u64 = 90;
pub const RELOAD_SECONDS: u64 = 120;
pub const WARNING_SECONDS: u64 = 12;
pub const BLAST_RADIUS: f32 = 9.;
pub const BLAST_DAMAGE: u32 = 2400;

pub fn launch_limit(empires: usize) -> usize {
    (empires + 2).max(5)
}

/// An empty silo needs no entry. A ready missile waits until ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiloState {
    Preparing { ready_at: u64 },
    Reloading { empty_at: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Silo {
    pub id: EntityId,
    pub owner: PlayerId,
    pub state: SiloState,
}

/// A public warning. Flight continues even if the silo is lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strike {
    pub silo: EntityId,
    pub owner: PlayerId,
    pub target: (i32, i32),
    pub impact: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Missiles {
    pub silos: Vec<Silo>,
    /// Only flights and recent impacts. Two can land on the same tick.
    pub strikes: Vec<Strike>,
    pub fired: u8,
}

impl Missiles {
    pub fn remaining(&self, empires: usize) -> usize {
        launch_limit(empires).saturating_sub(usize::from(self.fired))
    }

    /// The match ends at this tick, even if nobody is still playing then.
    pub fn final_impact(&self, empires: usize) -> Option<u64> {
        let last = self.strikes.last()?;
        (self.remaining(empires) == 0).then_some(last.impact)
    }

    pub fn state(&self, id: EntityId) -> Option<SiloState> {
        self.silos.iter().find(|s| s.id == id).map(|s| s.state)
    }

    pub fn ready(&self, id: EntityId, tick: u64) -> bool {
        matches!(self.state(id), Some(SiloState::Preparing { ready_at }) if ready_at <= tick)
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        // Preserve checkpoints for matches without missiles.
        if self.fired == 0 && self.silos.is_empty() && self.strikes.is_empty() {
            return;
        }
        h.bytes(b"missiles");
        h.u8(self.fired);
        h.len(self.silos.len());
        for silo in &self.silos {
            h.u64(silo.id.0);
            h.u8(silo.owner.0);
            match silo.state {
                SiloState::Preparing { ready_at } => {
                    h.u8(0);
                    h.u64(ready_at);
                }
                SiloState::Reloading { empty_at } => {
                    h.u8(1);
                    h.u64(empty_at);
                }
            }
        }
        h.len(self.strikes.len());
        for strike in &self.strikes {
            h.u64(strike.silo.0);
            h.u8(strike.owner.0);
            h.i32(strike.target.0);
            h.i32(strike.target.1);
            h.u64(strike.impact);
        }
    }
}
