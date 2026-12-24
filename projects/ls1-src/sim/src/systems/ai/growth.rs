//! How an opponent grows with the ages: the army and the workforce it aims
//! for, from its age and its population cap, and how much it orders at once.
use super::*;

/// The age (its order) by which an army has grown from the opening's share
/// of the population cap to the level's full one: the Industrial Age.
const GROWN_BY: u32 = 6;

/// How much of the army it wants comes before the next age, a city and
/// everything else it saves for, in percent.
const FLOOR: u32 = 50;
/// And how much before the rest of what makes a realm: temple, castle, siege
/// factory, its soldiers' upgrades.
const MOST: u32 = 75;

/// The room up to which its workforce keeps pace with its population cap;
/// of what is past that it takes half as much, and its army the rest.
const FULL_HOUSE: u32 = 120;

/// With fewer places left than this it has no room for a larger army: what
/// it wants next may be a trebuchet, which takes so many.
const LAST_PLACES: u32 = 4;

/// It trains its first wave this long before it may first attack, in ticks.
const WAVE_LEAD: u64 = 2 * 60 * 20;

/// More of its room goes to its workforce in its first ages, in percent of
/// its usual share: this much more in the first, and less with every age
/// until its army is grown. The hands it has early pay for everything after.
const FIRST_HANDS: u32 = 30;

/// Engines per soldier-sized place in its army, from the age that allows
/// them: one place in this many goes to an engine.
const ENGINE_PLACES: u32 = 7;
/// The most engines it keeps, whatever its army.
const MOST_ENGINES: u32 = 7;

/// A second university comes this many ages in at the earliest, less one,
/// and a third an age later.
const MORE_SCHOLARS_FROM: u32 = 3;

/// The most units it orders at one decision.
const MOST_ORDERS: u32 = 8;
/// With the price of this many soldiers to spare, it can afford to lose them.
const LOSSES: u32 = 12;

/// Fishing boats it keeps in the last ages, for the gold everything then
/// costs.
const MOST_BOATS: u32 = 6;

impl Turn<'_> {
    /// People its age and research have room for.
    fn room(&self) -> u32 {
        self.state.population_cap
    }

    /// The army it aims for now, in places under its population cap: its
    /// opening number in the first age, and from then on a share of the cap
    /// that grows to its level's ([`AiProfile::army_share`]) by the
    /// Industrial Age.
    pub(super) fn army_wanted(&self) -> u32 {
        let opening = self.profile.soldiers;
        let age = self.age_order();
        if age <= 1 || lab_settled(self).0 == 0 {
            return opening;
        }
        let first_cap = self.rules.data.tech_tree.first_age().population_cap.max(1);
        let from = opening * 100 / first_cap;
        let (steps, grown) = (GROWN_BY - 1, (age - 1).min(GROWN_BY - 1));
        let share = (from * (steps - grown) + lab_settled(self).0 * grown) / steps;
        // For the lab: PLAY=<player>:late_share=80 is the share it goes for with more than 5,000 in store.
        let late = lab_words("PLAY").iter().filter(|(p, _)| *p == self.player.0).find_map(|(_, w)| w.strip_prefix("late_share=")).map(|n| n.parse::<u32>().unwrap());
        let share = late.filter(|_| self.state.resources.total() > 5000).map_or(share, |more| share.max(more));
        (self.room() * share / 100).max(opening)
    }

    /// The part of [`Self::army_wanted`] that comes before anything it
    /// saves up for: a guard in the first age, or its first wave once it may
    /// soon attack, and half its army after. With a larger army known to it,
    /// enough to keep pace with that. But no more than it has room for:
    /// its citizens, scholars and ships may leave too little, and then only
    /// the next age brings more.
    pub(super) fn army_floor(&self) -> u32 {
        let floor = self.planned_floor().max(self.army_to_match());
        let left = self.room().saturating_sub(self.committed_population());
        if left < LAST_PLACES {
            floor.min(self.army_size())
        } else {
            floor
        }
    }

    /// The soldiers it needs to keep pace with the largest army it knows a
    /// rival to have ([`AiProfile::keeps_pace`]), in places like its own.
    /// With far fewer it may lose its cities to them.
    pub(super) fn army_to_match(&self) -> u32 {
        if self.profile.keeps_pace == 0 {
            return 0;
        }
        let mut armies: BTreeMap<PlayerId, u32> = BTreeMap::new();
        for soldier in self.known_soldiers() {
            if soldier.unit_type.is_land_military() {
                let def = self.rules.data.unit_defs.for_type(soldier.unit_type);
                *armies.entry(soldier.owner).or_default() += def.map_or(1, |def| def.population);
            }
        }
        let largest = armies.into_values().max().unwrap_or(0);
        (largest * self.profile.keeps_pace + 50) / 100
    }

    fn planned_floor(&self) -> u32 {
        if self.climbs_early() {
            return if self.goes_to_war_within(WAVE_LEAD) {
                self.first_wave()
            } else {
                self.guard()
            };
        }
        let lean = match self.profile.strategy {
            Strategy::Warmonger => FLOOR + lab_settled(self).2,
            Strategy::Merchant | Strategy::Isolationist => FLOOR - 10,
            Strategy::Expansionist | Strategy::Balanced => FLOOR,
        };
        (self.army_wanted() * lab_number(self.player, "lean", lean.into()) as u32).div_ceil(100)
    }

    /// The soldiers it wants before anything else once it has a barracks.
    pub(super) fn guard(&self) -> u32 {
        self.profile.soldiers.div_ceil(EARLY_GUARD)
    }

    /// The soldiers of its first wave: two thirds of its opening army.
    pub(super) fn first_wave(&self) -> u32 {
        (self.profile.soldiers * 2).div_ceil(3)
    }

    /// Whether it may attack for the first time within `ticks`, or could
    /// have already.
    pub(super) fn goes_to_war_within(&self, ticks: u64) -> bool {
        self.now.saturating_add(ticks) >= self.profile.first_attack
    }

    /// The part of its army that comes before the rest of its plans.
    pub(super) fn most_of_the_army(&self) -> u32 {
        (self.army_wanted() * MOST).div_ceil(100)
    }

    /// Citizens it keeps: its opening's, more with each age, or its level's
    /// share of the population cap ([`AiProfile::work_share`]) if that is
    /// more, and a few for every city it founds for land. None beyond those
    /// it has while some have nothing to do.
    pub(super) fn citizens_wanted(&self) -> u32 {
        let mut steady = self.profile.citizens + self.citizens_for_the_age();
        if self.profile.work_share == 0 && self.age_order() > 1 {
            steady += ADVANCING_CITIZENS;
        }
        let (room, mut share) = (self.room(), lab_settled(self).1);
        let to_go = GROWN_BY.saturating_sub(self.age_order());
        share += share * FIRST_HANDS * to_go / (100 * (GROWN_BY - 1));
        let first = room.min(FULL_HOUSE);
        let share = (first * 2 + (room - first)) * share / 200;
        if self.idle.is_empty() {
            steady.max(share) + self.hands_for_its_land()
        } else {
            steady
        }
    }

    /// Siege engines it keeps with its army once it has a siege factory.
    pub(super) fn engines_wanted(&self) -> u32 {
        if !self.profile.besieges {
            return 0;
        }
        let usual = (self.army_wanted() / ENGINE_PLACES / 2).clamp(1, MOST_ENGINES);
        usual + u32::from(self.profile.answers && self.is_known_for(&ENGINES))
    }

    /// Fishing boats it keeps: more once ages, research and soldiers cost
    /// gold, and one to a fish site at most, since each site feeds one.
    pub(super) fn boats_wanted(&self) -> u32 {
        (FISHING_BOATS + self.age_order().saturating_sub(3))
            .min(MOST_BOATS)
            .min(self.fish_sites().len() as u32)
    }

    /// Universities it keeps scholars in: one, and another in a second city
    /// (and a third) in the later ages, if knowledge is still what it is
    /// short of. An opponent that founds no cities has a second one only in
    /// its last age, for its soldiers' upgrades.
    pub(super) fn universities_wanted(&self) -> u32 {
        let has = self.count_buildings(BuildingType::University);
        let most = if self.profile.expands {
            3
        } else if self.next_age().is_none() {
            2
        } else {
            1
        };
        let short = self.state.resources.knowledge < self.comfort() / 2;
        if has > 0 && has < most && short && self.age_order() >= MORE_SCHOLARS_FROM + has {
            has + 1
        } else {
            has.max(1)
        }
    }

    /// Barracks it trains at: another from the Medieval Age, and a third
    /// from the Industrial Age for an opponent that founds cities. (None
    /// more for a level that improves nothing.)
    pub(super) fn barracks_wanted(&self) -> u32 {
        if !self.profile.improves {
            return 1;
        }
        let age = self.age_order();
        1 + u32::from(age >= 3) + u32::from(age >= GROWN_BY && self.profile.expands)
    }

    /// Units it may order at one decision: one in the first ages, and more as
    /// its realm grows, so its pauses don't hold its spending back. The
    /// barracks and stables of cities it took count: a large empire raises a
    /// lost army again sooner than a small one.
    pub(super) fn orders_at_once(&self) -> u32 {
        let camps = self.count_buildings(BuildingType::Barracks)
            + self.count_buildings(BuildingType::Stable);
        self.age_order().div_ceil(2).max(camps / 2).min(MOST_ORDERS)
    }

    /// Whether it has so much in store that a lost army is soon made good:
    /// what [`LOSSES`] soldiers cost, besides what it likes to keep.
    pub(super) fn can_replace_an_army(&self) -> bool {
        let Some(soldier) = self.price_of(UnitType::Infantry) else {
            return false;
        };
        let (stock, comfort) = (self.state.resources, self.comfort());
        ResourceType::ALL
            .into_iter()
            .filter(|&r| soldier.get(r) > 0)
            .all(|r| stock.get(r) >= comfort + soldier.get(r) * LOSSES)
    }
}

/// For the lab: the shares for soldiers and workers, and a warmonger's lean, once its war years are over (WARYEARS).
fn lab_settled(turn: &Turn) -> (u32, u32, u32) {
    static SAID: std::sync::OnceLock<Option<Vec<u32>>> = std::sync::OnceLock::new();
    let said = SAID.get_or_init(|| std::env::var("WARYEARS").ok().map(|s| s.split('/').map(|n| n.parse().unwrap()).collect())); let p = &turn.profile;
    match said {
        Some(n) if p.strategy == Strategy::Warmonger && turn.now >= p.first_attack + u64::from(n[0]) * 1200 => (((p.army_share * 100 + 67) / 135 * n[1] + 50) / 100, ((p.work_share * 100 + 45) / 90 * n[2] + 50) / 100, n[3]),
        _ => (p.army_share, p.work_share, 15),
    }
}
