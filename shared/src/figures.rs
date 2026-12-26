//! What a match's history keeps of each player, reckoned from snapshots: a
//! player's figures at the end, and a timeline of how the match went, for
//! the graphs.
//!
//! The server reckons them for a multiplayer match and the game for a
//! single-player one, from the same snapshots, by these same functions, so
//! the two kinds of match read alike in a history.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{AgeId, BuildingType, EntityType, PlayerId, UnitType, WorldSnapshot};

/// Seconds of match time between two samples of a [`Timeline`].
pub const SAMPLE_SECONDS: u32 = 30;

/// One player's figures at one moment of a match.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Figures {
    /// Their age, counted from 1 (0 if it is not known).
    pub age: u8,
    pub population: u32,
    /// Units that fight, ships included ([`UnitType::MILITARY`]).
    pub army: u32,
    /// Their share of the map's land, in thousandths.
    pub land: u32,
    /// Everything their workers bring in a minute, every resource together.
    pub income: u32,
    /// Finished wonders they hold.
    pub wonders: u32,
    /// Goals they have reached.
    pub goals: u32,
    /// Everything they have taken as loot, every resource together.
    pub loot: u32,
}

/// `player`'s figures in `snapshot`. `age_order` gives an age's place among
/// the ages, from 1: the tech tree knows it, which `shared` does not.
pub fn figures(
    snapshot: &WorldSnapshot,
    player: PlayerId,
    age_order: impl Fn(&AgeId) -> u8,
) -> Figures {
    let Some(state) = snapshot.players.iter().find(|p| p.id == player) else {
        return Figures::default();
    };
    let mut army = 0;
    let mut wonders = 0;
    for entity in snapshot.entities.iter().filter(|e| e.owner == Some(player)) {
        match entity.entity_type {
            EntityType::Unit(unit) if UnitType::MILITARY.contains(&unit) => army += 1,
            EntityType::Building(building)
                if BuildingType::WONDERS.contains(&building) && entity.construction.is_none() =>
            {
                wonders += 1;
            }
            _ => {}
        }
    }
    Figures {
        age: age_order(&state.current_age),
        population: state.population,
        army,
        land: state.land_share,
        income: state.income.total(),
        wonders,
        goals: state.goals.len().min(u32::MAX as usize) as u32,
        loot: state.looted.total(),
    }
}

/// How a match went: every player's population, army, land and income
/// every [`SAMPLE_SECONDS`], and when each reached each age.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timeline {
    /// Seconds of match time between samples.
    pub every: u32,
    /// The players, by id, in the order each sample lists them.
    pub players: Vec<u8>,
    pub samples: Vec<Sample>,
    pub ages: Vec<AgeMark>,
}

/// One moment of a [`Timeline`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    /// Seconds of match time.
    pub at: u32,
    /// For each of [`Timeline::players`]: population, army, land, income.
    pub values: Vec<[u32; 4]>,
}

/// A player reached an age.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgeMark {
    pub player: u8,
    /// Seconds of match time.
    pub at: u32,
    /// The age, counted from 1.
    pub age: u8,
}

impl Timeline {
    /// Most samples a timeline is read with: twelve hours of a match.
    pub const MOST_SAMPLES: usize = 12 * 60 * 60 / SAMPLE_SECONDS as usize;

    /// Whether this is a timeline a game could have made: what a server
    /// checks of one a game reports.
    pub fn is_sound(&self) -> bool {
        self.every == SAMPLE_SECONDS
            && self.players.len() <= usize::from(crate::MAX_PLAYERS)
            && self.samples.len() <= Self::MOST_SAMPLES
            && self
                .samples
                .iter()
                .all(|sample| sample.values.len() == self.players.len())
            && self.ages.len() <= self.players.len() * 16
    }
}

/// Builds a [`Timeline`] from the snapshots of a match as it is played:
/// shown every tick, it samples on each [`SAMPLE_SECONDS`] of match time
/// and marks each age as it is reached.
#[derive(Debug, Clone)]
pub struct TimelineBuilder {
    tick_rate: u64,
    timeline: Timeline,
    /// Each player's age as last seen.
    ages: BTreeMap<u8, u8>,
    /// The tick of the next sample.
    next: u64,
}

impl TimelineBuilder {
    pub fn new(tick_rate: u32) -> Self {
        Self {
            tick_rate: u64::from(tick_rate.max(1)),
            timeline: Timeline {
                every: SAMPLE_SECONDS,
                ..Timeline::default()
            },
            ages: BTreeMap::new(),
            next: 0,
        }
    }

    /// A builder that carries on from `timeline`, as far as it went: for a
    /// saved match carried on.
    pub fn resume(tick_rate: u32, timeline: Timeline) -> Self {
        let mut builder = Self::new(tick_rate);
        let next_second = timeline
            .samples
            .last()
            .map_or(0, |sample| sample.at + SAMPLE_SECONDS);
        builder.next = u64::from(next_second) * builder.tick_rate;
        for mark in &timeline.ages {
            let age = builder.ages.entry(mark.player).or_insert(0);
            *age = (*age).max(mark.age);
        }
        builder.timeline = Timeline {
            every: SAMPLE_SECONDS,
            ..timeline
        };
        builder
    }

    /// Take in the world as of `snapshot`.
    pub fn observe(&mut self, snapshot: &WorldSnapshot, age_order: impl Fn(&AgeId) -> u8) {
        let at = (snapshot.tick / self.tick_rate).min(u64::from(u32::MAX)) as u32;
        // A player's age is cheap to read: every tick.
        for player in &snapshot.players {
            let age = age_order(&player.current_age);
            let seen = self.ages.entry(player.id.0).or_insert(0);
            if age > *seen {
                // The first age is where everyone starts: not news.
                if *seen > 0 {
                    self.timeline.ages.push(AgeMark {
                        player: player.id.0,
                        at,
                        age,
                    });
                }
                *seen = age;
            }
        }
        if snapshot.tick < self.next || self.timeline.samples.len() >= Timeline::MOST_SAMPLES {
            return;
        }
        self.next = (snapshot.tick / (self.tick_rate * u64::from(SAMPLE_SECONDS)) + 1)
            * self.tick_rate
            * u64::from(SAMPLE_SECONDS);
        if self.timeline.players.is_empty() {
            self.timeline.players = snapshot.players.iter().map(|p| p.id.0).collect();
        }
        let values = self
            .timeline
            .players
            .iter()
            .map(|id| {
                let f = figures(snapshot, PlayerId(*id), &age_order);
                [f.population, f.army, f.land, f.income]
            })
            .collect();
        self.timeline.samples.push(Sample { at, values });
    }

    /// The timeline so far.
    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    pub fn finish(self) -> Timeline {
        self.timeline
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntityId, EntitySnapshot, PlayerSnapshot, ResourceBundle};

    fn age(id: &AgeId) -> u8 {
        match id.0.as_str() {
            "first" => 1,
            "second" => 2,
            _ => 0,
        }
    }

    fn player(id: u8, age: &str) -> PlayerSnapshot {
        PlayerSnapshot {
            id: PlayerId(id),
            resources: ResourceBundle::ZERO,
            population: 7,
            population_cap: 20,
            current_age: AgeId::new(age),
            researched_techs: Vec::new(),
            storage: ResourceBundle::ZERO,
            income: ResourceBundle::new(10, 20, 3).with_gold(4),
            ordered: Vec::new(),
            status: Default::default(),
            capital: None,
            land_share: 125,
            settled_share: 0,
            wins_at: None,
            classic: Default::default(),
            trade_roads: Vec::new(),
            ruler: None,
            rares: Vec::new(),
            looted: ResourceBundle::new(1, 2, 0),
            goals: vec!["a".into(), "b".into()],
            resigned: false,
        }
    }

    fn entity(id: u64, owner: u8, kind: EntityType, construction: Option<f32>) -> EntitySnapshot {
        EntitySnapshot {
            id: EntityId(id),
            entity_type: kind,
            position: [0.0; 3],
            owner: Some(PlayerId(owner)),
            health: None,
            selected_by: Vec::new(),
            citizen: None,
            production_queue: None,
            construction,
            workplace: None,
            fishing: None,
            inside: None,
            exploring: false,
            combat: None,
            assimilating: None,
            trade: None,
            facing: None,
            vocation: None,
            standing: None,
            merchant: None,
            gate_upgrades: Vec::new(),
            air: None,
            air_base: None,
        }
    }

    fn world(tick: u64, ages: [&str; 2]) -> WorldSnapshot {
        let mut snapshot = WorldSnapshot::new(tick);
        snapshot.players = vec![player(1, ages[0]), player(2, ages[1])];
        snapshot.entities = vec![
            entity(1, 1, EntityType::Unit(UnitType::Infantry), None),
            entity(2, 1, EntityType::Unit(UnitType::Warship), None),
            entity(3, 1, EntityType::Unit(UnitType::Citizen), None),
            entity(4, 1, EntityType::Building(BuildingType::WONDERS[0]), None),
            entity(
                5,
                1,
                EntityType::Building(BuildingType::WONDERS[1]),
                Some(0.5),
            ),
            entity(6, 2, EntityType::Unit(UnitType::Archer), None),
        ];
        snapshot
    }

    #[test]
    fn a_players_figures_count_what_is_theirs() {
        let snapshot = world(0, ["second", "first"]);
        let mine = figures(&snapshot, PlayerId(1), age);
        assert_eq!(
            mine,
            Figures {
                age: 2,
                population: 7,
                // A soldier and a ship, not the citizen.
                army: 2,
                land: 125,
                income: 37,
                // The finished wonder, not the foundation.
                wonders: 1,
                goals: 2,
                loot: 3,
            }
        );
        assert_eq!(figures(&snapshot, PlayerId(2), age).army, 1);
        assert_eq!(figures(&snapshot, PlayerId(5), age), Figures::default());
    }

    #[test]
    fn a_timeline_samples_every_thirty_seconds_and_marks_new_ages() {
        let rate = 20;
        let mut builder = TimelineBuilder::new(rate);
        for tick in 0..=(u64::from(rate) * 95) {
            let ages = if tick >= 20 * 50 {
                ["second", "first"]
            } else {
                ["first", "first"]
            };
            builder.observe(&world(tick, ages), age);
        }
        let timeline = builder.finish();
        assert_eq!(timeline.players, vec![1, 2]);
        let at: Vec<u32> = timeline.samples.iter().map(|s| s.at).collect();
        assert_eq!(at, vec![0, 30, 60, 90]);
        assert_eq!(timeline.samples[0].values[0], [7, 2, 125, 37]);
        assert_eq!(
            timeline.ages,
            vec![AgeMark {
                player: 1,
                at: 50,
                age: 2
            }]
        );
        assert!(timeline.is_sound());

        // Carried on from a save, it goes on where it stopped.
        let mut resumed = TimelineBuilder::resume(rate, timeline.clone());
        for tick in (u64::from(rate) * 95)..=(u64::from(rate) * 125) {
            resumed.observe(&world(tick, ["second", "first"]), age);
        }
        let resumed = resumed.finish();
        let at: Vec<u32> = resumed.samples.iter().map(|s| s.at).collect();
        assert_eq!(at, vec![0, 30, 60, 90, 120]);
        assert_eq!(resumed.ages.len(), 1, "the age is not news twice");
    }

    #[test]
    fn a_timeline_that_could_not_be_made_is_turned_away() {
        let mut timeline = Timeline {
            every: SAMPLE_SECONDS,
            players: vec![1, 2],
            samples: vec![Sample {
                at: 0,
                values: vec![[1, 2, 3, 4]],
            }],
            ages: Vec::new(),
        };
        assert!(!timeline.is_sound(), "a sample short of a player");
        timeline.samples[0].values.push([0; 4]);
        assert!(timeline.is_sound());
        timeline.every = 1;
        assert!(!timeline.is_sound());
    }
}
