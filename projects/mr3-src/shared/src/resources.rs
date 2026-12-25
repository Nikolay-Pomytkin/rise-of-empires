//! Resource types and bundles
//!
//! Resources are the core economy types: food, wood, stone, gold,
//! knowledge and oil.

use serde::{Deserialize, Serialize};

/// The resource types in the game. Farms produce food, lumber camps wood,
/// mines stone, fishing boats food and gold, caravans gold, scholars at a
/// university knowledge, and oil wells (from the Industrial Age) oil.
///
/// As a map node (`EntityType::ResourceNode`), `Wood` is a tree, `Stone` a
/// mountain peak, `Food` a fish site in the water and `Oil` a seep, which
/// an oil well stands beside. There are no gold or knowledge nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResourceType {
    Food,
    Wood,
    Stone,
    Gold,
    Knowledge,
    Oil,
}

impl ResourceType {
    /// All resource types for iteration
    pub const ALL: [ResourceType; 6] = [
        ResourceType::Food,
        ResourceType::Wood,
        ResourceType::Stone,
        ResourceType::Gold,
        ResourceType::Knowledge,
        ResourceType::Oil,
    ];

    /// Side of one of its nodes' square footprint, in tiles: a tree or a
    /// fish site takes one, a mountain peak two.
    pub fn footprint(self) -> u32 {
        match self {
            ResourceType::Stone => 3,
            // A square patch of crude, which an oil well covers.
            ResourceType::Oil => 3,
            _ => 1,
        }
    }

    /// Half the side of the solid part of a node, which units walk around,
    /// in tiles. Less than its footprint: workers stand close beside it.
    /// Fish sites are not solid: boats sail over them.
    pub fn solid_half(self) -> f32 {
        match self {
            ResourceType::Stone => 1.3,
            ResourceType::Oil => 0.6,
            ResourceType::Wood => 0.3,
            _ => 0.0,
        }
    }

    /// Lower-case name ("food", "knowledge").
    pub fn word(self) -> &'static str {
        match self {
            ResourceType::Food => "food",
            ResourceType::Wood => "wood",
            ResourceType::Stone => "stone",
            ResourceType::Gold => "gold",
            ResourceType::Knowledge => "knowledge",
            ResourceType::Oil => "oil",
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
    #[serde(default)]
    pub gold: u32,
    #[serde(default)]
    pub knowledge: u32,
    #[serde(default)]
    pub oil: u32,
}

impl ResourceBundle {
    pub const ZERO: ResourceBundle = ResourceBundle {
        food: 0,
        wood: 0,
        stone: 0,
        gold: 0,
        knowledge: 0,
        oil: 0,
    };

    /// Food, wood and stone, with no gold or knowledge.
    pub fn new(food: u32, wood: u32, stone: u32) -> Self {
        Self {
            food,
            wood,
            stone,
            ..Self::ZERO
        }
    }

    /// The same amount of every resource.
    pub fn splat(amount: u32) -> Self {
        Self {
            food: amount,
            wood: amount,
            stone: amount,
            gold: amount,
            knowledge: amount,
            oil: amount,
        }
    }

    /// This bundle with `gold` gold.
    pub fn with_gold(self, gold: u32) -> Self {
        Self { gold, ..self }
    }

    /// This bundle with `knowledge` knowledge.
    pub fn with_knowledge(self, knowledge: u32) -> Self {
        Self { knowledge, ..self }
    }

    /// This bundle with `oil` oil.
    pub fn with_oil(self, oil: u32) -> Self {
        Self { oil, ..self }
    }

    /// Get the amount of a specific resource type
    pub fn get(&self, resource_type: ResourceType) -> u32 {
        match resource_type {
            ResourceType::Food => self.food,
            ResourceType::Wood => self.wood,
            ResourceType::Stone => self.stone,
            ResourceType::Gold => self.gold,
            ResourceType::Knowledge => self.knowledge,
            ResourceType::Oil => self.oil,
        }
    }

    /// Set the amount of a specific resource type
    pub fn set(&mut self, resource_type: ResourceType, amount: u32) {
        match resource_type {
            ResourceType::Food => self.food = amount,
            ResourceType::Wood => self.wood = amount,
            ResourceType::Stone => self.stone = amount,
            ResourceType::Gold => self.gold = amount,
            ResourceType::Knowledge => self.knowledge = amount,
            ResourceType::Oil => self.oil = amount,
        }
    }

    /// Each resource scaled by `numerator / denominator`, rounded down.
    pub fn scaled(&self, numerator: u32, denominator: u32) -> Self {
        let mut out = Self::ZERO;
        for resource in ResourceType::ALL {
            let amount = u64::from(self.get(resource)) * u64::from(numerator)
                / u64::from(denominator.max(1));
            out.set(resource, amount.min(u64::from(u32::MAX)) as u32);
        }
        out
    }

    /// Add resources from another bundle
    pub fn add(&mut self, other: &ResourceBundle) {
        for resource in ResourceType::ALL {
            self.set(
                resource,
                self.get(resource).saturating_add(other.get(resource)),
            );
        }
    }

    /// Subtract resources, returning true if successful (had enough)
    pub fn subtract(&mut self, other: &ResourceBundle) -> bool {
        if !self.can_afford(other) {
            return false;
        }
        for resource in ResourceType::ALL {
            self.set(resource, self.get(resource) - other.get(resource));
        }
        true
    }

    /// Check if we have at least as much as the other bundle
    pub fn can_afford(&self, cost: &ResourceBundle) -> bool {
        ResourceType::ALL
            .iter()
            .all(|&resource| self.get(resource) >= cost.get(resource))
    }

    /// Get total resources, at most `u32::MAX`.
    pub fn total(&self) -> u32 {
        ResourceType::ALL.iter().fold(0, |sum: u32, &resource| {
            sum.saturating_add(self.get(resource))
        })
    }
}

impl std::ops::Add for ResourceBundle {
    type Output = Self;

    fn add(mut self, other: Self) -> Self {
        ResourceBundle::add(&mut self, &other);
        self
    }
}

impl std::ops::AddAssign for ResourceBundle {
    fn add_assign(&mut self, other: Self) {
        self.add(&other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_total_stops_at_the_largest_number() {
        assert_eq!(ResourceBundle::new(1, 2, 3).with_gold(4).total(), 10);
        assert_eq!(ResourceBundle::splat(u32::MAX).total(), u32::MAX);
    }
}
