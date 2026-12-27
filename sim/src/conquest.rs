//! The single-player campaign map. Its provinces and empires span many
//! battles, so neither a map tile nor a seat in a battle identifies one.
//! Only a new campaign reads this board. Skirmishes don't pay for it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use shared::EmpireId;

use crate::{rng::SplitMix, AgeDef, EmpireData, TechTree};

pub mod encounter;
mod goods;
mod heritage;
pub use goods::Good;
pub use heritage::{defenses, Deployment, Landmark, MAX_STRENGTH};
mod position;
mod strategy;
pub use position::{Expedition, Position, Target};
pub use strategy::{
    reward, Action, Battle, Campaign, Card, Instant, Outcome, Reward, TurnEvent, CARD_COST,
    FORTIFY_COST, IMPROVE_COST, RECRUIT_COST,
};

pub const TURNS_PER_AGE: u32 = 3;

/// Starting and final ages for every battle in the same strategic turn.
/// An invasion and the responses to it all precede the next world turn.
pub fn battle_ages(tree: &TechTree, completed_turns: u32) -> (&AgeDef, &AgeDef) {
    let mut world = tree.first_age();
    for _ in 0..completed_turns / TURNS_PER_AGE {
        let Some(next) = tree.next_age(&world.id) else {
            break;
        };
        world = next;
    }
    (world, tree.next_age(&world.id).unwrap_or(world))
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum Starts {
    #[default]
    Historical,
    Shuffled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Route {
    Land,
    Sea,
}

/// What the preview offers if the province has no owner. Shuffling can
/// leave even a historical homeland unoccupied.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Neutral {
    Claim,
    Settle,
    Hold,
    Stronghold,
}

#[derive(Debug)]
pub struct Province {
    pub name: String,
    pub neutral: Neutral,
    pub good: Good,
    pub wonder: Option<Landmark>,
    pub routes: BTreeMap<String, Route>,
}

#[derive(Debug)]
pub struct Board {
    provinces: BTreeMap<String, Province>,
    homelands: BTreeMap<String, EmpireId>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    name: String,
    neutral: Neutral,
    good: Good,
    wonder: Option<Landmark>,
    home: Option<String>,
    #[serde(default)]
    land: Vec<String>,
    #[serde(default)]
    sea: Vec<String>,
}

impl Board {
    pub fn world(empires: &EmpireData) -> Result<Self, String> {
        Self::read(include_str!("../../assets/data/conquest.roe"), empires)
    }

    fn read(data: &str, empires: &EmpireData) -> Result<Self, String> {
        let entries: Vec<Entry> = ron::from_str(data).map_err(|e| e.to_string())?;
        let mut provinces = BTreeMap::new();
        let mut homelands = BTreeMap::new();
        let mut missing: BTreeSet<_> = empires.empires.keys().map(|e| &e.0).collect();
        let mut sites = BTreeSet::new();
        for entry in &entries {
            if entry.wonder.is_some_and(|w| !sites.insert(w)) {
                return Err(format!("Duplicate wonder in {}", entry.id));
            }
            let province = Province {
                name: entry.name.clone(),
                neutral: entry.neutral,
                good: entry.good,
                wonder: entry.wonder,
                routes: BTreeMap::new(),
            };
            if entry.id.trim().is_empty() || entry.name.trim().is_empty() {
                return Err("Each province needs an ID and a name".into());
            }
            if provinces.insert(entry.id.clone(), province).is_some() {
                return Err(format!("Repeated province {}", entry.id));
            }
            if let Some(home) = &entry.home {
                if !missing.remove(home) {
                    return Err(format!("Unknown or repeated homeland for {home}"));
                }
                homelands.insert(entry.id.clone(), EmpireId::new(home));
            }
        }
        if let Some(empire) = missing.first() {
            return Err(format!("No homeland for {empire}"));
        }
        for Entry { id, land, sea, .. } in entries {
            for (kind, destinations) in [(Route::Land, land), (Route::Sea, sea)] {
                for other in destinations {
                    if other == id {
                        return Err(format!("Route from {id} to itself"));
                    }
                    for (a, b) in [(&id, &other), (&other, &id)] {
                        let province = provinces
                            .get_mut(a)
                            .ok_or_else(|| format!("Unknown province {a}"))?;
                        if province.routes.insert(b.clone(), kind).is_some() {
                            return Err(format!("Repeated route between {id} and {other}"));
                        }
                    }
                }
            }
        }
        let board = Self {
            provinces,
            homelands,
        };
        if !board.open_routes(&board.homelands) {
            return Err("Every homeland needs access to all neutral provinces".into());
        }
        Ok(board)
    }

    pub fn provinces(&self) -> &BTreeMap<String, Province> {
        &self.provinces
    }

    // Start on neutral ground and allow a route to end at a capital but
    // never pass through it. Reaching every province this way means every
    // empire can explore the neutral world before declaring war.
    fn open_routes(&self, capitals: &BTreeMap<String, EmpireId>) -> bool {
        let first = self.provinces.keys().find(|id| !capitals.contains_key(*id));
        first.is_some_and(|id| {
            self.distances(id, |p| capitals.contains_key(p)).len() == self.provinces.len()
        })
    }

    // Distance in strategic moves. Sea lanes count as one route.
    fn distances<'a>(
        &'a self,
        start: &'a str,
        stop: impl Fn(&str) -> bool,
    ) -> BTreeMap<&'a str, usize> {
        let mut steps = BTreeMap::from([(start, 0)]);
        let mut queue = VecDeque::from([start]);
        while let Some(here) = queue.pop_front() {
            if stop(here) {
                continue;
            }
            let next = steps[here] + 1;
            for there in self.provinces[here].routes.keys() {
                if let std::collections::btree_map::Entry::Vacant(slot) = steps.entry(there) {
                    slot.insert(next);
                    queue.push_back(there);
                }
            }
        }
        steps
    }

    /// One capital per empire. Save the result with the campaign so a
    /// balance adjustment to the opening never relocates an existing army.
    pub fn capitals(&self, starts: Starts, seed: u64) -> BTreeMap<String, EmpireId> {
        if starts == Starts::Historical {
            return self.homelands.clone();
        }

        let mut rng = SplitMix(seed);
        for _ in 0..16 {
            let seats = self.spread(&mut rng);
            if self.open_routes(&seats) {
                return seats;
            }
        }
        // On a tighter future board, keep setup bounded. The historical
        // sites were checked at load, and the empires can still swap homes.
        let mut empires: Vec<_> = self.homelands.values().cloned().collect();
        self.homelands
            .keys()
            .map(|id| (id.clone(), empires.swap_remove(rng.below(empires.len()))))
            .collect()
    }

    fn spread(&self, rng: &mut SplitMix) -> BTreeMap<String, EmpireId> {
        // Choose the next site as far as possible from its closest rival.
        // Both the first site and tied choices depend on the campaign seed.
        // Shuffle the seats too, so one empire doesn't always pick first.
        let mut empires: Vec<_> = self.homelands.values().collect();
        let mut nearest: BTreeMap<_, _> = self
            .provinces
            .keys()
            .map(|id| (id.as_str(), usize::MAX))
            .collect();
        let mut seats = BTreeMap::new();
        while !empires.is_empty() {
            let farthest = nearest.values().max().unwrap();
            let sites: Vec<_> = nearest
                .iter()
                .filter_map(|(&id, d)| (d == farthest).then_some(id))
                .collect();
            let site = sites[rng.below(sites.len())];
            let empire = empires.swap_remove(rng.below(empires.len()));
            seats.insert(site.to_owned(), empire.clone());
            for (id, distance) in self.distances(site, |_| false) {
                nearest
                    .entry(id)
                    .and_modify(|old| *old = (*old).min(distance));
            }
        }
        seats
    }
}

#[cfg(test)]
mod tests;
