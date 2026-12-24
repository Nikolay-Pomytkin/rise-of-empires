//! A temperament varies the timing and scale of an opening. A strategy
//! changes which opportunities the opponent acts on, within its difficulty.
//! `ai/styles.rs` says who plays which.
use super::*;

/// A minute of the match, in ticks.
const MINUTE: i64 = 60 * 20;

/// The age (its order) from which an expansionist on Medium founds a second
/// settlement to trade with.
const CLAIMS_ANOTHER_FROM: u32 = 4;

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

/// How a style bends the numbers of the opponent's level. Each pays for what
/// it has more of with less of something else, so none is stronger than the
/// others.
struct Bend {
    /// Percent of the soldiers it opens with, and of its shares of the
    /// population cap for soldiers and for workers.
    soldiers: u32,
    army: u32,
    work: u32,
    /// Minutes its first attack comes later than usual, or sooner.
    waits: i64,
}

impl Strategy {
    fn bend(self) -> Bend {
        let (soldiers, army, work, waits) = match self {
            Self::Balanced => (100, 100, 100, 0),
            // War first, with fewer hands to pay for it.
            Self::Warmonger => (150, 135, 90, -3),
            // Land and hands first, and a smaller army that comes later.
            Self::Expansionist => (65, 80, 115, 5),
            // As many of each as anybody, but they stay at home.
            Self::Isolationist => (100, 100, 100, 6),
            // Rich first: a small guard, and no war of its own for long.
            Self::Merchant => (60, 70, 120, 10),
        };
        Bend {
            soldiers,
            army,
            work,
            waits,
        }
    }
}

impl AiProfile {
    pub(super) fn specialize(self, strategy: Strategy) -> Self {
        self.lab_specialize(strategy, strategy.bend())
    }
    pub(super) fn lab_bent(self, player: PlayerId, strategy: Strategy) -> Self {
        let bend = lab_words("PLAY").iter().filter(|(p, _)| *p == player.0).find_map(|(_, w)| w.strip_prefix("bend=")).map(|said| {
            let n: Vec<i64> = said.split('_').map(|n| n.parse().unwrap()).collect();
            Bend { soldiers: n[0] as u32, army: n[1] as u32, work: n[2] as u32, waits: n[3] }
        });
        // BEND=Warmonger:150_120_95_-3: the same for everyone who plays that style.
        let bend = bend.or_else(|| std::env::var("BEND").ok().and_then(|said| said.split(',').find_map(|part| part.split_once(':').filter(|(style, _)| *style == format!("{strategy:?}")).map(|(_, said)| {
            let n: Vec<i64> = said.split('_').map(|n| n.parse().unwrap()).collect();
            Bend { soldiers: n[0] as u32, army: n[1] as u32, work: n[2] as u32, waits: n[3] }
        }))));
        self.lab_specialize(strategy, bend.unwrap_or_else(|| strategy.bend()))
    }
    fn lab_specialize(mut self, strategy: Strategy, bend: Bend) -> Self {
        self.strategy = strategy;
        let part = |n: u32, percent: u32| (n * percent + 50) / 100;
        self.soldiers = part(self.soldiers, bend.soldiers).max(1);
        self.army_share = part(self.army_share, bend.army);
        self.work_share = part(self.work_share, bend.work);
        self.first_attack = self.first_attack.saturating_add_signed(bend.waits * MINUTE);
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
                // On Medium the others trade with a second city. It puts
                // more hands to work in its first.
                if !self.expands {
                    self.work_share += 3;
                }
            }
            Strategy::Merchant => {
                self.work[1].1 = 10;
                self.improves_first = false;
            }
            Strategy::Warmonger => {
                self.improves_first = false;
                self.barracks_lead = 2;
                self.work[0].1 = 10;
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
                    && self.count_buildings(BuildingType::TownCenter) <= self.cities_to_claim()
                    && !self.needs_a_dockyard() =>
            {
                // Claim the next city at half strength. On Medium this is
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

    /// The cities besides its capital that an expansionist claims as soon as
    /// half its army is up: one, and on Medium, which founds no more for its
    /// growth ([`AiProfile::expands`]), another from the Gunpowder Age.
    fn cities_to_claim(&self) -> u32 {
        1 + u32::from(!self.profile.expands && self.age_order() >= CLAIMS_ANOTHER_FROM)
    }
}
