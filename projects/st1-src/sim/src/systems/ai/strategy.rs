//! A temperament varies the timing and scale of an opening. A strategy
//! changes which opportunities the opponent acts on, within its difficulty.
//! `ai/styles.rs` says who plays which.
use super::*;

const MINUTE: u64 = 60 * 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    Balanced,
    Expansionist,
    Isolationist,
    Merchant,
    Warmonger,
}

impl Strategy {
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

/// `part` percent of `n`, to the nearest whole one, and never none of it.
fn percent(n: u32, part: u32) -> u32 {
    ((n * part + 50) / 100).max(n.min(1))
}

impl AiProfile {
    /// This profile bent to `strategy`: when it goes to war, and how it
    /// divides its people between fighting and working. Each style pays for
    /// what it has more of with less of the other, so none is stronger than
    /// the rest.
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
                self.first_attack += 6 * MINUTE;
            }
            // Rich first: a small guard, many hands, and no war of its own
            // for a good while...
            Strategy::Merchant => {
                self.work[1].1 = 10;
                self.improves_first = false;
                self.soldiers = percent(self.soldiers, 60);
                self.army_share = percent(self.army_share, 70);
                self.work_share = percent(self.work_share, 120);
                self.first_attack += 10 * MINUTE;
            }
            // ...and war first: more soldiers, and off as soon as the first
            // of them are up.
            Strategy::Warmonger => {
                self.improves_first = false;
                self.barracks_lead = 2;
                self.work[0].1 = 10;
                self.soldiers = percent(self.soldiers, 150);
                self.army_share = percent(self.army_share, 135);
                self.work_share = percent(self.work_share, 90);
                self.first_attack /= 2;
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
            // Behind no more than a guard: its cities come before its army.
            Strategy::Expansionist if !self.needs_a_dockyard() => {
                let progress = self.spread(army);
                self.settle(progress)
            }
            _ => false,
        }
    }

    /// Work toward an expansionist's next city: its second as soon as it is
    /// out of the first age, and each after that once half its opening army
    /// is up. On Medium the second is the normal trade settlement, which must
    /// be far enough away to pay, and the last.
    fn spread(&mut self, army: u32) -> Progress {
        let (mut towns, mut growing) = (0, false);
        for b in self.own_buildings() {
            if b.building_type == BuildingType::TownCenter {
                towns += 1;
                growing |= b.under_construction;
            }
        }
        if growing {
            return Progress::Underway;
        }
        if towns > 1 && (!self.profile.expands || army * 2 < self.profile.soldiers) {
            return Progress::OutOfReach;
        }
        if !self.profile.expands {
            self.found_a_trading_city()
        } else if towns >= self.towns_wanted() {
            Progress::OutOfReach
        } else if towns < self.modifiers().city_limit() as usize {
            self.found_city()
        } else {
            self.raise_the_city_limit()
        }
    }
}
