//! What a unit does after what it is doing.

use bevy_ecs::prelude::*;
use shared::UnitOrder;

/// One order waiting for one unit.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Waiting {
    /// As the player gave it, to the whole group.
    pub order: UnitOrder,
    /// The unit's own place in it: its spot in the group's formation, for an
    /// order to a place, or where the piece of wall stands that it builds
    /// first.
    pub spot: Option<(f32, f32)>,
}

/// The orders a unit has waiting (`GameCommand::Queue`), the next one first
/// and at most [`shared::MOST_WAITING`]. `next_orders_system` takes them off
/// one by one. A unit with nothing waiting doesn't have this.
#[derive(Component, Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OrderQueue(pub Vec<Waiting>);
