//! Unit components

use bevy_ecs::prelude::*;
use shared::{Domain, EntityId, UnitType};

use crate::data::UnitDef;

/// Marker component for unit entities
#[derive(Component, Clone, Debug)]
pub struct Unit {
    pub unit_type: UnitType,
    /// Base movement speed (tiles per second)
    pub move_speed: f32,
}

impl Unit {
    pub fn from_def(def: &UnitDef) -> Self {
        Self {
            unit_type: def.unit_type,
            move_speed: def.speed,
        }
    }
}

/// Marker for citizen-specific behavior
#[derive(Component, Clone, Debug, Default)]
pub struct Citizen;

/// Marker for soldier units (stub for future combat)
#[derive(Component, Clone, Debug, Default)]
pub struct Soldier;

/// Where a unit may go. Ships are always at sea. Land units take to the
/// water, rowing little boats, while their owner has a finished dockyard
/// (`sailing_system`).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mobility(pub Domain);

/// A fishing boat's job: the fish site it was sent to, whether it is there
/// casting its nets, and its catch in progress (thousandths of a unit).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fisher {
    pub node: Option<EntityId>,
    pub casting: bool,
    pub food_milli: u32,
    pub gold_milli: u32,
}

impl Fisher {
    /// Leave the fish site (a new order).
    pub fn stop(&mut self) {
        self.node = None;
        self.casting = false;
    }
}

/// A unit inside a building, working there out of sight (a scholar in its
/// university). It takes no orders and doesn't move.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inside(pub EntityId);
