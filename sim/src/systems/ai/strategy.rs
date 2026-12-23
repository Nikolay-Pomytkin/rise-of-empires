//! A temperament varies the timing and scale of an opening. A strategy
//! changes which opportunities the opponent acts on, within its difficulty.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    Balanced,
    Expansionist,
    Isolationist,
    Merchant,
    Warmonger,
}

impl Strategy {
    /// Rotate the four seats together so a four-opponent match always
    /// includes every style. This uses no rolls from the decision stream.
    pub fn for_seat(difficulty: AiDifficulty, seed: u64, player: PlayerId) -> Self {
        if matches!(difficulty, AiDifficulty::Easy | AiDifficulty::Peaceful) {
            return Self::Balanced;
        }
        let offset = (seed ^ (seed >> 32)) as u8;
        match offset.wrapping_add(player.0) % 4 {
            0 => Self::Expansionist,
            1 => Self::Isolationist,
            2 => Self::Merchant,
            _ => Self::Warmonger,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::Expansionist => "Expansionist",
            Self::Isolationist => "Isolationist",
            Self::Merchant => "Merchant",
            Self::Warmonger => "Warmonger",
        }
    }
}

impl AiProfile {
    pub(super) fn specialize(mut self, strategy: Strategy) -> Self {
        self.strategy = strategy;
        match strategy {
            Strategy::Balanced => {}
            Strategy::Expansionist => {
                if self.expands {
                    self.improves_first = false;
                    self.expand_lead = 2;
                    self.work[1].1 = 10;
                }
            }
            Strategy::Isolationist => {
                self.improves_first = true;
                self.expand_lead = 0;
                self.work[2].1 = 6;
                self.army_share = self.army_share * 95 / 100;
            }
            // Fewer soldiers and more hands...
            Strategy::Merchant => {
                self.work[1].1 = 10;
                self.improves_first = false;
                self.army_share = self.army_share * 90 / 100;
                self.work_share += 2;
            }
            // ...and the other way round.
            Strategy::Warmonger => {
                self.improves_first = false;
                self.barracks_lead = 2;
                self.work[0].1 = 10;
                self.army_share = self.army_share * 110 / 100;
                self.work_share = self.work_share.saturating_sub(2);
            }
        }
        self
    }
}

impl Turn<'_> {
    /// One discretionary purchase. Never hold up the ordinary build order
    /// waiting for it, or spend from a second copy of the turn's budget.
    pub(super) fn strategic_purchase(&mut self, army: u32) -> bool {
        if self.profile.strategy == Strategy::Balanced
            || self.state.current_age.0 == self.rules.data.tech_tree.first_age().id
        {
            return false;
        }
        // Get a harbor before spending a charter on another inland city.
        // With no water in reach, leave the coastal settlement to found_city.
        if self.rivals_overseas() {
            if self.needs_a_dockyard() && self.construct(BuildingType::Dockyard) {
                return true;
            }
            if self.has_a_finished(BuildingType::Dockyard) {
                // The first fishing boat can finance an escort. Never wait
                // for a ship if the landing force is ready before it is.
                if self.fish_in_reach() && self.train(UnitType::FishingBoat, 1) {
                    return true;
                }
                if self.profile.warships == 0
                    && army * 2 >= self.profile.soldiers
                    && self.train(UnitType::Warship, 1)
                {
                    return true;
                }
            }
        }
        match self.profile.strategy {
            Strategy::Warmonger
                if self.profile.rides
                    && !self
                        .own_buildings()
                        .any(|b| b.building_type == BuildingType::Stable) =>
            {
                self.construct(BuildingType::Stable)
                    || self.unlock(BuildingType::Stable) == Progress::Ordered
            }
            Strategy::Merchant
                if self.count_units(UnitType::Caravan) < 2 && !self.needs_a_dockyard() =>
            {
                self.trade_for_gold() == Progress::Ordered
            }
            Strategy::Isolationist if self.profile.fortifies => {
                self.build_a_temple() == Progress::Ordered || self.fortify() == Progress::Ordered
            }
            Strategy::Expansionist
                if army * 2 >= self.profile.soldiers
                    && self
                        .own_buildings()
                        .filter(|b| b.building_type == BuildingType::TownCenter)
                        .count()
                        == 1
                    && !self.needs_a_dockyard() =>
            {
                // Claim the second city at half strength. On Medium this is
                // the normal trade settlement and must be far enough to pay.
                if !self.profile.expands {
                    self.found_a_trading_city() == Progress::Ordered
                } else if self.modifiers().city_limit() < 2 {
                    self.raise_the_city_limit() == Progress::Ordered
                } else {
                    self.found_city() == Progress::Ordered
                }
            }
            _ => false,
        }
    }
}
