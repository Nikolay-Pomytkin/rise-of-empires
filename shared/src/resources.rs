//! Resource types and bundles
//!
//! Resources are the core economy types: food, wood, stone.

use serde::{Deserialize, Serialize};

/// The resource types in the game. Farms produce food, lumber camps wood,
/// and mines stone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResourceType {
    Food,
    Wood,
    Stone,
}

impl ResourceType {
    /// All resource types for iteration
    pub const ALL: [ResourceType; 3] =
        [ResourceType::Food, ResourceType::Wood, ResourceType::Stone];

    /// Side of one of its nodes' square footprint, in tiles: a tree takes
    /// one, a mountain peak two.
    pub fn footprint(self) -> u32 {
        match self {
            ResourceType::Stone => 2,
            ResourceType::Food | ResourceType::Wood => 1,
        }
    }

    /// Half the side of the solid part of a node, which units walk around,
    /// in tiles. Less than its footprint: workers stand close beside it.
    pub fn solid_half(self) -> f32 {
        match self {
            ResourceType::Stone => 0.85,
            ResourceType::Food | ResourceType::Wood => 0.3,
        }
    }
}

/// A bundle of resources (used for costs, storage, etc.)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceBundle {
    #[serde(default)]
    pub food: u32,
    #[serde(default)]
    pub wood: u32,
    #[serde(default)]
    pub stone: u32,
}

impl ResourceBundle {
    pub const ZERO: ResourceBundle = ResourceBundle {
        food: 0,
        wood: 0,
        stone: 0,
    };

    pub fn new(food: u32, wood: u32, stone: u32) -> Self {
        Self { food, wood, stone }
    }

    /// Get the amount of a specific resource type
    pub fn get(&self, resource_type: ResourceType) -> u32 {
        match resource_type {
            ResourceType::Food => self.food,
            ResourceType::Wood => self.wood,
            ResourceType::Stone => self.stone,
        }
    }

    /// Set the amount of a specific resource type
    pub fn set(&mut self, resource_type: ResourceType, amount: u32) {
        match resource_type {
            ResourceType::Food => self.food = amount,
            ResourceType::Wood => self.wood = amount,
            ResourceType::Stone => self.stone = amount,
        }
    }

    /// Add resources from another bundle
    pub fn add(&mut self, other: &ResourceBundle) {
        self.food = self.food.saturating_add(other.food);
        self.wood = self.wood.saturating_add(other.wood);
        self.stone = self.stone.saturating_add(other.stone);
    }

    /// Subtract resources, returning true if successful (had enough)
    pub fn subtract(&mut self, other: &ResourceBundle) -> bool {
        if self.can_afford(other) {
            self.food -= other.food;
            self.wood -= other.wood;
            self.stone -= other.stone;
            true
        } else {
            false
        }
    }

    /// Check if we have at least as much as the other bundle
    pub fn can_afford(&self, cost: &ResourceBundle) -> bool {
        self.food >= cost.food && self.wood >= cost.wood && self.stone >= cost.stone
    }

    /// Get total resources
    pub fn total(&self) -> u32 {
        self.food + self.wood + self.stone
    }
}

impl std::ops::Add for ResourceBundle {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            food: self.food.saturating_add(other.food),
            wood: self.wood.saturating_add(other.wood),
            stone: self.stone.saturating_add(other.stone),
        }
    }
}

impl std::ops::AddAssign for ResourceBundle {
    fn add_assign(&mut self, other: Self) {
        self.add(&other);
    }
}
