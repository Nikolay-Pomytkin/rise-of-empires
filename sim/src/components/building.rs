//! Building components

use bevy_ecs::prelude::*;
use shared::{BuildingType, ResourceBundle, UnitType};

use crate::data::UnitDef;

/// Marker component for building entities
#[derive(Component, Clone, Debug)]
pub struct Building {
    pub building_type: BuildingType,
    /// Size in tiles (width, depth)
    pub size: (u32, u32),
}

impl Building {
    /// Footprint comes from the shared placement rules.
    pub fn new(building_type: BuildingType) -> Self {
        let side = building_type.footprint();
        Self {
            building_type,
            size: (side, side),
        }
    }

    pub fn town_center() -> Self {
        Self::new(BuildingType::TownCenter)
    }

    pub fn barracks() -> Self {
        Self::new(BuildingType::Barracks)
    }
}

/// Marker for buildings that can receive resource drop-offs
#[derive(Component, Clone, Debug, Default)]
pub struct DropOffPoint;

/// Marker for TownCenter buildings
#[derive(Component, Clone, Debug, Default)]
pub struct TownCenter;

/// Marker for Barracks buildings (stub)
#[derive(Component, Clone, Debug, Default)]
pub struct Barracks;

/// Production queue for buildings that can train units
#[derive(Component, Clone, Debug, Default)]
pub struct ProductionQueue {
    pub items: Vec<ProductionItem>,
    /// Maximum queue size
    pub max_size: usize,
}

impl ProductionQueue {
    pub fn new(max_size: usize) -> Self {
        Self {
            items: Vec::new(),
            max_size,
        }
    }

    pub fn can_queue(&self) -> bool {
        self.items.len() < self.max_size
    }

    pub fn queue(&mut self, item: ProductionItem) -> bool {
        if self.can_queue() {
            self.items.push(item);
            true
        } else {
            false
        }
    }

    pub fn cancel(&mut self, index: usize) -> Option<ProductionItem> {
        if index < self.items.len() {
            Some(self.items.remove(index))
        } else {
            None
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn current(&self) -> Option<&ProductionItem> {
        self.items.first()
    }

    pub fn current_mut(&mut self) -> Option<&mut ProductionItem> {
        self.items.first_mut()
    }
}

/// An item in a production queue
#[derive(Clone, Debug)]
pub struct ProductionItem {
    pub unit_type: UnitType,
    pub cost: ResourceBundle,
    /// Population the unit takes once it spawns
    pub population: u32,
    pub ticks_remaining: u32,
    pub total_ticks: u32,
}

impl ProductionItem {
    pub fn from_def(def: &UnitDef) -> Self {
        Self {
            unit_type: def.unit_type,
            cost: def.cost.clone().into(),
            population: def.population,
            ticks_remaining: def.train_time_ticks,
            total_ticks: def.train_time_ticks,
        }
    }

    pub fn progress(&self) -> f32 {
        if self.total_ticks == 0 {
            1.0
        } else {
            1.0 - (self.ticks_remaining as f32 / self.total_ticks as f32)
        }
    }

    pub fn tick(&mut self) -> bool {
        if self.ticks_remaining > 0 {
            self.ticks_remaining -= 1;
        }
        self.ticks_remaining == 0
    }
}

/// Spawn point for units produced by this building
#[derive(Component, Clone, Debug)]
pub struct SpawnPoint {
    /// Offset from building center where units spawn
    pub offset_x: f32,
    pub offset_z: f32,
}

impl Default for SpawnPoint {
    fn default() -> Self {
        Self {
            offset_x: 0.0,
            offset_z: 2.5,
        }
    }
}
