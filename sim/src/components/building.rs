//! Building components

use bevy_ecs::prelude::*;
use shared::{
    BuildingDef, BuildingType, GateUpgrade, NodeClaim, QueueKind, ResourceBundle, ResourceType,
    UnitType,
};

use crate::data::UnitDef;

/// Marker component for building entities
#[derive(Component, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Building {
    pub building_type: BuildingType,
    /// Side of the square footprint, in tiles.
    pub footprint: u32,
}

impl Building {
    pub fn new(def: &BuildingDef) -> Self {
        Self {
            building_type: def.building_type,
            footprint: def.footprint,
        }
    }
}

/// A building whose foundation is laid but which citizens haven't finished.
/// While present the building does nothing (no training, research or work).
#[derive(Component, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct UnderConstruction {
    /// Work done, in hundredths of a builder-tick (so speed bonuses can add
    /// fractions of a tick without floats).
    pub progress: u32,
    /// Work needed: `build_ticks * 100`.
    pub total: u32,
}

impl UnderConstruction {
    pub fn new(build_ticks: u32) -> Self {
        Self {
            progress: 0,
            total: build_ticks.max(1) * 100,
        }
    }

    /// Progress as a fraction, 0..=1.
    pub fn fraction(&self) -> f32 {
        self.progress as f32 / self.total as f32
    }
}

/// A building citizens work in to produce a resource.
#[derive(Component, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Workplace {
    pub resource: ResourceType,
    pub slots: u32,
    /// Production per working citizen per tick, in thousandths of a unit.
    pub milli_per_tick: u32,
    /// Fractional production not yet paid out, in thousandths.
    pub accumulator: u32,
    /// Extra output from its city's granary or lumber mill, in percent.
    /// Refreshed every tick by `work_system`.
    pub city_boost: u32,
    /// Waiting for `claim_nodes_system` to claim its resource nodes (for
    /// workplaces whose workers each need a node; see `WorkDef::per_node`).
    pub claim_pending: bool,
    /// The nodes it claimed, one per slot, each with where its worker
    /// stands.
    pub nodes: Vec<NodeClaim>,
}

impl Workplace {
    pub fn new(resource: ResourceType, slots: u32, per_minute: u32, tick_rate: u32) -> Self {
        Self {
            resource,
            slots,
            milli_per_tick: per_minute * 1000 / (60 * tick_rate.max(1)),
            accumulator: 0,
            city_boost: 0,
            claim_pending: false,
            nodes: Vec::new(),
        }
    }
}

/// Marker for TownCenter buildings
#[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct TownCenter;

/// A building that arms its city's town center while it stands finished (a
/// temple: `arms_city` in buildings.roe). The town center then shoots
/// (`tower_volleys` in `combat.rs`).
#[derive(Component, Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct ArmsCity;

/// Marker for Barracks buildings
#[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Barracks;

/// Marker for wonders: one of a kind in the world. Once finished one can't
/// be attacked, and every other foundation of it is lost (`wonder_system`).
#[derive(Component, Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Wonder;

/// A building that sends out a unit of its owner's every so often (the
/// Terracotta Army), while finished and settled and while they have room.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Levy {
    pub unit: UnitType,
    /// Ticks between units.
    pub every: u32,
    /// Ticks until the next; held at 0 while there is no room for it.
    pub ticks_left: u32,
}

/// Special fittings a gate has been given (`GameCommand::UpgradeGate`), in
/// the order they were fitted. A gate fitted with arrow slits shoots
/// (`tower_volleys` in `combat.rs`); one with none is just a gate.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GateUpgrades(pub Vec<GateUpgrade>);

impl GateUpgrades {
    /// Whether this gate already has `kind` fitted.
    pub fn has(&self, kind: GateUpgrade) -> bool {
        self.0.contains(&kind)
    }

    /// Fit `kind`, returning false (and changing nothing) if it has it
    /// already.
    pub fn give(&mut self, kind: GateUpgrade) -> bool {
        if self.has(kind) {
            return false;
        }
        self.0.push(kind);
        true
    }
}

/// Marker for buildings that research technologies and ages
#[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Researcher;

/// Production queue for buildings that train units or research
#[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct ProductionQueue {
    pub items: Vec<ProductionItem>,
    /// Maximum queue size
    pub max_size: usize,
    /// Where trained units go.
    pub rally: Option<shared::RallyPoint>,
}

impl ProductionQueue {
    pub fn new(max_size: usize) -> Self {
        Self {
            items: Vec::new(),
            max_size,
            rally: None,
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

/// An item in a production queue: a unit to train or a tech/age to research.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ProductionItem {
    pub kind: QueueKind,
    pub cost: ResourceBundle,
    /// Population the unit takes once it spawns (0 for research)
    pub population: u32,
    pub ticks_remaining: u32,
    pub total_ticks: u32,
    /// Speed-bonus progress carried between ticks, in hundredths of a tick.
    pub bonus_carry: u32,
}

impl ProductionItem {
    /// A unit, at the price the player pays for it.
    pub fn unit(def: &UnitDef, cost: ResourceBundle) -> Self {
        Self {
            kind: QueueKind::Unit(def.unit_type),
            cost,
            population: def.population,
            ticks_remaining: def.train_time_ticks,
            total_ticks: def.train_time_ticks,
            bonus_carry: 0,
        }
    }

    pub fn research(id: &str, cost: ResourceBundle, ticks: u32) -> Self {
        Self {
            kind: QueueKind::Research(id.to_owned()),
            cost,
            population: 0,
            ticks_remaining: ticks,
            total_ticks: ticks,
            bonus_carry: 0,
        }
    }

    pub fn progress(&self) -> f32 {
        if self.total_ticks == 0 {
            1.0
        } else {
            1.0 - (self.ticks_remaining as f32 / self.total_ticks as f32)
        }
    }

    /// Advance one tick, plus `bonus_percent` of a tick from speed bonuses.
    /// Returns true when the item is finished.
    pub fn advance(&mut self, bonus_percent: u32) -> bool {
        let mut steps = 1;
        self.bonus_carry += bonus_percent;
        while self.bonus_carry >= 100 {
            self.bonus_carry -= 100;
            steps += 1;
        }
        self.ticks_remaining = self.ticks_remaining.saturating_sub(steps);
        self.ticks_remaining == 0
    }
}

/// Spawn point for units produced by this building
#[derive(Component, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SpawnPoint {
    /// Offset from building center where units spawn
    pub offset_x: f32,
    pub offset_z: f32,
}

impl SpawnPoint {
    /// Just off the building's front corner, the one nearest the camera (grid
    /// -x, -z), so new units appear in view rather than behind the building.
    pub fn in_front(footprint: u32) -> Self {
        let reach = footprint as f32 / 2.0 + 0.6;
        Self {
            offset_x: -reach,
            offset_z: -reach,
        }
    }
}

impl Default for SpawnPoint {
    fn default() -> Self {
        Self {
            offset_x: 0.0,
            offset_z: 2.5,
        }
    }
}
