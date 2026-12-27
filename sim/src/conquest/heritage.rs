//! A province's buildings defend that province alone. Its landmark helps
//! the holder even on the other side of the world. Neither is a bonus card.
use super::{reward, Board, Campaign, Neutral, Reward};
use serde::{Deserialize, Serialize};
use shared::{BuildingType, EmpireId, ResourceBundle, UnitType};

/// Historical sites on the strategic map, distinct from the wonders a
/// citizen can construct inside a skirmish.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum Landmark {
    Pharos,
    Persepolis,
    Nalanda,
    Angkor,
    Zimbabwe,
    MachuPicchu,
    ChichenItza,
    Orkhon,
    Carthage,
}

impl Landmark {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pharos => "Great Lighthouse",
            Self::Persepolis => "Gates of Persepolis",
            Self::Nalanda => "Nalanda",
            Self::Angkor => "Angkor Wat",
            Self::Zimbabwe => "Great Zimbabwe",
            Self::MachuPicchu => "Machu Picchu",
            Self::ChichenItza => "Chichén Itzá",
            Self::Orkhon => "Orkhon Monuments",
            Self::Carthage => "Harbours of Carthage",
        }
    }

    pub fn bonus(self) -> &'static str {
        match self {
            Self::Pharos => "+1 scout",
            Self::Persepolis => "+1 archer",
            Self::Nalanda => "+50 knowledge",
            Self::Angkor => "+1 citizen",
            Self::Zimbabwe => "+100 gold",
            Self::MachuPicchu => "+100 food",
            Self::ChichenItza => "+100 stone",
            Self::Orkhon => "+1 cavalry",
            Self::Carthage => "+100 wood",
        }
    }

    pub fn unit(self) -> Option<UnitType> {
        match self {
            Self::Pharos => Some(UnitType::Scout),
            Self::Persepolis => Some(UnitType::Archer),
            Self::Angkor => Some(UnitType::Citizen),
            Self::Orkhon => Some(UnitType::Cavalry),
            _ => None,
        }
    }

    pub(super) fn grant(self, stock: &mut ResourceBundle) {
        match self {
            Self::Nalanda => stock.knowledge += 50,
            Self::Zimbabwe => stock.gold += 100,
            Self::MachuPicchu => stock.food += 100,
            Self::ChichenItza => stock.stone += 100,
            Self::Carthage => stock.wood += 100,
            _ => {}
        }
    }
}

/// Frozen with a pending expedition. A missing deployment means a legacy
/// battle, which must still be playable with its original starting forces.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Deployment {
    pub strength: u8,
    /// In seat order, always human first.
    pub wonders: [Vec<Landmark>; 2],
}

pub const MAX_STRENGTH: u8 = 6;

/// Building order doubles as the placement priority on a cramped shore.
pub fn defenses(strength: u8, age: u8) -> impl Iterator<Item = BuildingType> {
    use BuildingType::*;
    [
        (2, 1, Barracks),
        (3, 1, Library),
        (4, 1, Farm),
        (5, 2, Temple),
        (6, 3, Castle),
    ]
    .into_iter()
    .filter_map(move |(level, first, kind)| (strength >= level && age >= first).then_some(kind))
}

impl Campaign {
    pub fn wonders(&self, board: &Board, owner: &EmpireId) -> Vec<Landmark> {
        board
            .provinces()
            .iter()
            .filter(|(id, _)| self.position.owner(id) == Some(owner))
            .filter_map(|(_, province)| province.wonder)
            .collect()
    }

    /// Garrisons and adjacent armies affect battle odds and troop count,
    /// never the infrastructure of the province.
    pub fn strength(&self, board: &Board, id: &str) -> u8 {
        let Some(province) = board.provinces().get(id) else {
            return 0;
        };
        let bastion = u8::from(reward(id) == Reward::Bastion);
        if self.position.owner(id).is_none() {
            return match province.neutral {
                Neutral::Stronghold => 3 + bastion,
                _ => 0,
            };
        }
        1 + 2 * u8::from(self.position.capital_of(id).is_some())
            + bastion
            + 2 * u8::from(self.fortified(id))
            + self.improvements(id)
    }
}
