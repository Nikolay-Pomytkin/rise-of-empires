//! A province supplies its current owner in every real-time encounter.
//! This is separate from strategic tribute, and from one-use spoils.
use super::{Board, Campaign};
use serde::Deserialize;
use shared::{EmpireId, ResourceBundle, ResourceType};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
pub enum Good {
    Grain,
    Fish,
    Timber,
    Marble,
    Iron,
    Spices,
    Furs,
    Silk,
    Silver,
    Papyrus,
    Books,
}

impl Good {
    pub fn name(self) -> &'static str {
        match self {
            Self::Grain => "Grain",
            Self::Fish => "Fish",
            Self::Timber => "Timber",
            Self::Marble => "Marble",
            Self::Iron => "Iron",
            Self::Spices => "Spices",
            Self::Furs => "Furs",
            Self::Silk => "Silk",
            Self::Silver => "Silver",
            Self::Papyrus => "Papyrus",
            Self::Books => "Books",
        }
    }

    pub fn yield_per_minute(self) -> (ResourceType, u32) {
        match self {
            Self::Grain | Self::Fish => (ResourceType::Food, 10),
            Self::Timber => (ResourceType::Wood, 10),
            Self::Marble | Self::Iron => (ResourceType::Stone, 8),
            Self::Spices | Self::Furs | Self::Silk | Self::Silver => (ResourceType::Gold, 6),
            Self::Papyrus | Self::Books => (ResourceType::Knowledge, 4),
        }
    }
}

impl Campaign {
    /// Derive from ownership, so annexation, loss and recapture all transfer
    /// the same supply without modifying a second ledger.
    pub fn supplies(&self, board: &Board, empire: &EmpireId) -> ResourceBundle {
        let mut rates = ResourceBundle::ZERO;
        for (id, province) in board.provinces() {
            if self.position.owner(id) == Some(empire) {
                let (kind, amount) = province.good.yield_per_minute();
                rates.set(kind, rates.get(kind) + amount);
            }
        }
        rates
    }
}
