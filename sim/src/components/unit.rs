//! Unit components

use bevy_ecs::prelude::*;
use shared::UnitType;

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

/// Marker for villager-specific behavior
#[derive(Component, Clone, Debug, Default)]
pub struct Villager;

/// Marker for soldier units (stub for future combat)
#[derive(Component, Clone, Debug, Default)]
pub struct Soldier;
