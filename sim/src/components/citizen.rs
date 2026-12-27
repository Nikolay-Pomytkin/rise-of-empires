//! What a citizen is doing: building a site, working in a building, or
//! repairing one.

use bevy_ecs::prelude::*;
use shared::EntityId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Task {
    #[default]
    Idle,
    /// Construct this building.
    Build(EntityId),
    /// Work in this building, at one of its work slots.
    Work { building: EntityId, slot: u32 },
    /// Mend this damaged building of its owner's. Free, at the pace of
    /// construction.
    Repair(EntityId),
    /// Answering a bell, or inside the city once arrived. The former
    /// workplace is remembered, but its slot is free for someone else.
    Shelter {
        city: EntityId,
        work: Option<EntityId>,
        /// Give up if the route is still blocked at this tick.
        until: u64,
    },
}

/// A citizen's assignment. The citizen walks to `goal`; once it has
/// `arrived` it builds or works, facing `facing`.
#[derive(Component, Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct CitizenTask {
    pub task: Task,
    /// Grid point to stand on.
    pub goal: (f32, f32),
    /// Grid point to face while building or working.
    pub facing: (f32, f32),
    pub arrived: bool,
}

impl CitizenTask {
    pub fn idle() -> Self {
        Self::default()
    }

    pub fn building(&self) -> Option<EntityId> {
        match self.task {
            Task::Idle => None,
            Task::Shelter { city, .. } => Some(city),
            Task::Build(building) | Task::Work { building, .. } | Task::Repair(building) => {
                Some(building)
            }
        }
    }
}

/// How many ticks in a row a citizen has stood idle: no task, and not
/// walking anywhere. Past [`crate::systems::FIND_WORK_AFTER_SECONDS`] it
/// goes to work by itself (`find_work_system`).
#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub struct IdleTicks(pub u32);

/// A unit just trained at a building with a rally point. `rally_system`
/// gives it its orders and removes this the same tick.
#[derive(Component, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Rallying(pub shared::RallyPoint);
