//! How the borders of a match have moved, for the map at its end
//! (`ui/battle/borders.rs`).
//!
//! Who holds which tile follows from the claims on the land
//! (`shared::Claim`: a town center or a frontier castle, and how far it
//! reaches), which the client works out from every snapshot anyway
//! (`session::MatchInfo::observe`). So all that is kept is each change of
//! them and when it came: a few hundred in an hour of play. Presentation
//! only. A save takes them along (`save_load::SavedView`), so a match
//! carried on still knows how it began.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use shared::{Claim, EntityId, PlayerId};

/// Every change of the borders, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Chronicle {
    changes: Vec<Change>,
}

/// What was different at one tick from the last change before it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Change {
    tick: u64,
    /// The claims that are new, or reach as far as they didn't, or have a
    /// new owner.
    held: Vec<Held>,
    /// The ids of those that are gone.
    gone: Vec<u64>,
}

/// A [`Claim`], as short as a save can have it: its id, its owner, where it
/// is, how far it reaches and, for a frontier castle, its town center.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Held(u64, u8, f32, f32, f32, Option<u64>);

impl Held {
    fn of(claim: &Claim) -> Self {
        let owner = claim.owner.0;
        let (x, z, radius) = (claim.x, claim.z, claim.radius);
        Self(claim.id, owner, x, z, radius, claim.frontier_of)
    }

    fn claim(self) -> Claim {
        let Self(id, owner, x, z, radius, frontier_of) = self;
        Claim {
            id,
            owner: PlayerId(owner),
            x,
            z,
            radius,
            frontier_of,
        }
    }

    fn owner(self) -> PlayerId {
        PlayerId(self.1)
    }

    fn is_city(self) -> bool {
        self.5.is_none()
    }
}

/// Something that befell a city.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub tick: u64,
    /// Its town center.
    pub city: EntityId,
    pub what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Founded {
        by: PlayerId,
    },
    Taken {
        by: PlayerId,
        from: PlayerId,
    },
    /// The city is no more.
    Lost {
        by: PlayerId,
    },
    /// All the cities `player` still had are, at once: they gave up.
    Left {
        player: PlayerId,
    },
}

impl Chronicle {
    /// Take in the borders as they are at `tick`.
    pub fn note(&mut self, tick: u64, claims: &[Claim]) {
        let mut known = self.held(self.changes.len());
        let now = claims.iter().map(Held::of);
        let held: Vec<Held> = now
            .filter(|now| known.remove(&now.0) != Some(*now))
            .collect();
        let gone: Vec<u64> = known.into_keys().collect();
        if !held.is_empty() || !gone.is_empty() {
            self.changes.push(Change { tick, held, gone });
        }
    }

    /// The tick the borders are known from.
    pub fn begins(&self) -> Option<u64> {
        self.changes.first().map(|change| change.tick)
    }

    /// Whether there is anything to look back on.
    pub fn moved(&self) -> bool {
        self.changes.len() > 1
    }

    /// How many of the changes had come by `tick`.
    pub fn changes_by(&self, tick: u64) -> usize {
        self.changes.partition_point(|change| change.tick <= tick)
    }

    /// The claims as they were after so many `changes`.
    pub fn claims(&self, changes: usize) -> Vec<Claim> {
        self.held(changes).into_values().map(Held::claim).collect()
    }

    fn held(&self, changes: usize) -> BTreeMap<u64, Held> {
        let mut held = BTreeMap::new();
        for change in self.changes.iter().take(changes) {
            change.apply(&mut held);
        }
        held
    }

    /// Everyone who ever held land, in id order.
    pub fn players(&self) -> BTreeSet<PlayerId> {
        let held = self.changes.iter().flat_map(|change| &change.held);
        held.map(|held| held.owner()).collect()
    }

    /// What befell the cities, oldest first. The ones that were there to
    /// begin with are no news.
    pub fn events(&self) -> Vec<Event> {
        let mut events = Vec::new();
        let mut held: BTreeMap<u64, Held> = BTreeMap::new();
        for (index, change) in self.changes.iter().enumerate() {
            let before = held.clone();
            change.apply(&mut held);
            if index == 0 {
                continue;
            }
            let mut tell = |city: u64, what: What| {
                events.push(Event {
                    tick: change.tick,
                    city: EntityId(city),
                    what,
                });
            };
            for now in change.held.iter().filter(|now| now.is_city()) {
                let by = now.owner();
                match before.get(&now.0).map(|before| before.owner()) {
                    None => tell(now.0, What::Founded { by }),
                    Some(from) if from != by => tell(now.0, What::Taken { by, from }),
                    Some(_) => {}
                }
            }
            let mut left = BTreeSet::new();
            let gone = change.gone.iter().filter_map(|id| before.get(id));
            for city in gone.filter(|city| city.is_city()) {
                let by = city.owner();
                let stays = |held: &Held| held.is_city() && held.owner() == by;
                if held.values().any(stays) {
                    tell(city.0, What::Lost { by });
                } else if left.insert(by) {
                    tell(city.0, What::Left { player: by });
                }
            }
        }
        events
    }
}

impl Change {
    fn apply(&self, held: &mut BTreeMap<u64, Held>) {
        for id in &self.gone {
            held.remove(id);
        }
        held.extend(self.held.iter().map(|claim| (claim.0, *claim)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: PlayerId = PlayerId(1);
    const RIVAL: PlayerId = PlayerId(2);
    const THIRD: PlayerId = PlayerId(3);

    fn city(id: u64, owner: PlayerId) -> Claim {
        Claim::new(id, owner, id as f32 * 40., -8.5)
    }

    fn wide(claim: Claim) -> Claim {
        Claim {
            radius: claim.radius + 6.,
            ..claim
        }
    }

    /// Two cities, then a third is founded, reaches further, changes hands
    /// twice, and one of its captor's vanishes.
    fn told() -> Chronicle {
        let mut told = Chronicle::default();
        let castle = Claim {
            id: 9,
            frontier_of: Some(1),
            ..city(1, ME)
        };
        for (tick, claims) in [
            (0, vec![city(1, ME), city(2, RIVAL)]),
            (0, vec![city(1, ME), city(2, RIVAL)]),
            (600, vec![city(1, ME), city(2, RIVAL), city(3, ME)]),
            (900, vec![city(1, ME), city(2, RIVAL), wide(city(3, ME))]),
            (1200, vec![city(1, ME), city(2, RIVAL), city(3, RIVAL)]),
            (1300, vec![city(1, ME), castle, city(2, RIVAL), city(3, ME)]),
            (1400, vec![city(1, ME), castle, city(3, ME)]),
        ] {
            told.note(tick, &claims);
        }
        told
    }

    #[test]
    fn the_borders_are_known_as_they_were_at_any_moment() {
        let told = told();
        assert_eq!(told.changes.len(), 6);
        assert!(told.moved() && !Chronicle::default().moved());
        assert_eq!(told.begins(), Some(0));
        assert_eq!(told.players(), BTreeSet::from([ME, RIVAL]));
        let at = |tick| told.claims(told.changes_by(tick));
        assert_eq!(at(599), [city(1, ME), city(2, RIVAL)]);
        assert_eq!(at(600)[2], city(3, ME));
        assert_eq!(at(1100)[2], wide(city(3, ME)));
        assert_eq!(at(1200)[2], city(3, RIVAL));
        // Only what changed is kept.
        assert_eq!(told.changes[2].held, [Held::of(&wide(city(3, ME)))]);
        assert_eq!(told.changes[5].gone, [2]);
        let last: Vec<u64> = at(u64::MAX).iter().map(|claim| claim.id).collect();
        assert_eq!(last, [1, 3, 9]);
    }

    #[test]
    fn what_befell_the_cities_is_told_once_each() {
        let events = told().events();
        let event = |tick, city, what| Event {
            tick,
            city: EntityId(city),
            what,
        };
        assert_eq!(
            events,
            [
                event(600, 3, What::Founded { by: ME }),
                event(
                    1200,
                    3,
                    What::Taken {
                        by: RIVAL,
                        from: ME
                    }
                ),
                event(
                    1300,
                    3,
                    What::Taken {
                        by: ME,
                        from: RIVAL
                    }
                ),
                event(1400, 2, What::Left { player: RIVAL }),
            ]
        );
        // One who leaves takes every city along, and one city more or less
        // is only that.
        let mut told = Chronicle::default();
        let all = [city(1, ME), city(2, ME), city(3, RIVAL), city(4, RIVAL)];
        told.note(0, &all);
        told.note(20, &all[1..]);
        told.note(40, &all[1..2]);
        assert_eq!(
            told.events(),
            [
                event(20, 1, What::Lost { by: ME }),
                event(40, 3, What::Left { player: RIVAL }),
            ]
        );
    }

    #[test]
    fn a_save_takes_it_along() {
        let told = told();
        let text = ron::ser::to_string(&told).unwrap();
        assert!(text.len() < 420, "{} bytes: {text}", text.len());
        let mut back: Chronicle = ron::from_str(&text).unwrap();
        assert_eq!(back, told);
        // Carried on, it goes on from there.
        back.note(1500, &[city(1, ME), city(3, THIRD)]);
        assert_eq!(back.changes.len(), told.changes.len() + 1);
        assert_eq!(back.changes.last().unwrap().gone, [9]);
        assert_eq!(
            ron::from_str::<Chronicle>("[]").unwrap(),
            Chronicle::default()
        );
    }
}
