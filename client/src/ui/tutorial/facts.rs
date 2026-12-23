//! What the tutorial goes by: the player's side of one snapshot and their
//! selection ([`Facts`]), and whether a goal is met by them ([`reached`]).

use std::collections::{BTreeMap, BTreeSet};

use shared::{
    BuildingType, CitizenActivity, EntityId, EntitySnapshot, EntityType, PlayerStatus, QueueKind,
    ResourceBundle, UnitType,
};

use super::steps::{Goal, TRACKS};
use crate::session::SimSession;

/// A soldier counts as on the march once it has come this much of the way
/// from the player's capital to the rival's, in tiles.
pub const ON_THE_MARCH: f32 = 30.0;

/// The first age's level of one of the Library's tracks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub id: String,
    /// The track: "civic".
    pub line: String,
    pub done: bool,
    /// Under way or waiting its turn.
    pub ordered: bool,
}

impl Track {
    /// Neither done nor ordered.
    pub fn open(&self) -> bool {
        !self.done && !self.ordered
    }
}

/// The capital the player's rival began the match with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RivalCapital {
    pub at: (f32, f32),
    pub mine: bool,
    /// Health left, 0..1.
    pub health: f32,
    /// Seconds until it has settled under its captor.
    pub settles_in: Option<u32>,
}

/// What the goals are checked against.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// One of the player's citizens is selected.
    pub citizens_selected: bool,
    /// The player's buildings, begun or finished.
    pub buildings: Vec<BuildingType>,
    /// Those that stand finished and settled.
    pub finished: Vec<BuildingType>,
    /// Those going up with nobody building them or on the way to.
    pub unattended: Vec<BuildingType>,
    pub citizens: u32,
    pub soldiers: u32,
    /// The player's units and those in training, by type.
    pub units: BTreeMap<UnitType, u32>,
    pub training: BTreeMap<UnitType, u32>,
    /// How many more units the population cap has room for, counting those
    /// in training.
    pub room: u32,
    /// A scout of theirs is exploring by itself.
    pub exploring: bool,
    /// A caravan of theirs is on a route.
    pub trading: bool,
    /// A building of theirs that trains soldiers has a rally point.
    pub rally: bool,
    pub trade_roads: u32,
    /// How many rare resources they hold.
    pub rares: u32,
    /// The player's age, counted from 1, and how far along the next is
    /// once it is under way.
    pub age: u32,
    pub advancing: Option<f32>,
    /// The first age's levels of the Library's tracks, and how many of them
    /// the second age asks for.
    pub tracks: Vec<Track>,
    pub tracks_needed: u32,
    /// The second age's id.
    pub second_age: String,
    pub city_limit: u32,
    pub stock: ResourceBundle,
    pub storage: ResourceBundle,
    pub income: ResourceBundle,
    /// The rival's units and buildings.
    pub rivals: BTreeSet<EntityId>,
    pub rival_capital: Option<RivalCapital>,
    /// The player's soldiers on their way there ([`ON_THE_MARCH`]).
    pub marched: u32,
    pub won: bool,
    /// Everything in the snapshot: a rival building that changed hands is
    /// still here, taken rather than brought down.
    pub present: BTreeSet<EntityId>,
}

impl Facts {
    /// What the newest snapshot of a match on screen says; `None` before the
    /// first.
    pub fn of(session: &SimSession, selected: &[EntityId]) -> Option<Self> {
        let info = session.info.as_ref()?;
        let snapshot = session.current.as_ref()?;
        let player = session.player;
        let mut facts = Facts::default();
        let tree = info.tech_tree();
        let first = tree.first_age();
        let second = tree.next_age(&first.id);
        let capital = |me: bool| {
            let owner = |p: &&shared::PlayerSnapshot| (p.id == player) == me && p.capital.is_some();
            let id = snapshot.players.iter().find(owner)?.capital?;
            snapshot.entities.iter().find(|e| e.id == id)
        };
        let at = |city: &EntitySnapshot| (city.position[0], city.position[2]);
        facts.rival_capital = capital(false).map(|city| RivalCapital {
            at: at(city),
            mine: city.owner == Some(player),
            health: city
                .health
                .map_or(1.0, |(now, most)| now as f32 / most.max(1) as f32),
            settles_in: city
                .assimilating
                .map(|ticks| ticks.div_ceil(session.tick_rate.max(1))),
        });
        let march = facts.rival_capital.zip(capital(true)).map(|(city, home)| {
            let home = at(home);
            let whole = shared::distance(home.0, home.1, city.at.0, city.at.1);
            (city.at, whole - ON_THE_MARCH)
        });

        let mut sites: Vec<(EntityId, BuildingType)> = Vec::new();
        let mut attended: BTreeSet<EntityId> = BTreeSet::new();
        let mut researching: BTreeSet<&str> = BTreeSet::new();
        for entity in &snapshot.entities {
            facts.present.insert(entity.id);
            let unit_or_building = matches!(
                entity.entity_type,
                EntityType::Unit(_) | EntityType::Building(_)
            );
            match entity.owner {
                Some(owner) if owner == player => {}
                Some(_) => {
                    if unit_or_building {
                        facts.rivals.insert(entity.id);
                    }
                    continue;
                }
                None => continue,
            }
            match entity.entity_type {
                EntityType::Building(building) => {
                    facts.buildings.push(building);
                    if entity.construction.is_some() {
                        sites.push((entity.id, building));
                    } else if entity.assimilating.is_none() {
                        facts.finished.push(building);
                    }
                    let queue = entity.production_queue.as_ref();
                    let trains = matches!(building, BuildingType::Barracks | BuildingType::Stable);
                    facts.rally |= trains && queue.is_some_and(|queue| queue.rally.is_some());
                }
                EntityType::Unit(unit) => {
                    *facts.units.entry(unit).or_default() += 1;
                    facts.exploring |= entity.exploring;
                    facts.trading |= entity.trade.is_some();
                    if unit == UnitType::Citizen {
                        facts.citizens += 1;
                        facts.citizens_selected |= selected.contains(&entity.id);
                    }
                    if unit.is_military() {
                        facts.soldiers += 1;
                        let (x, z) = at(entity);
                        facts.marched += u32::from(march.is_some_and(|((cx, cz), left)| {
                            shared::distance(x, z, cx, cz) <= left
                        }));
                    }
                }
                EntityType::ResourceNode(_) => {}
            }
            if let Some(citizen) = &entity.citizen {
                let builds = matches!(
                    citizen.activity,
                    CitizenActivity::ToSite | CitizenActivity::Building
                );
                attended.extend(citizen.building.filter(|_| builds));
            }
            for (at, item) in entity
                .production_queue
                .iter()
                .flat_map(|queue| queue.items.iter().enumerate())
            {
                match &item.kind {
                    QueueKind::Unit(unit) => *facts.training.entry(*unit).or_default() += 1,
                    QueueKind::Research(id) => {
                        researching.insert(id);
                        if second.is_some_and(|age| age.id == *id) {
                            let left = item.ticks_remaining as f32 / item.total_ticks.max(1) as f32;
                            facts.advancing = Some(if at == 0 { 1.0 - left } else { 0.0 });
                        }
                    }
                }
            }
        }
        facts.unattended = sites
            .into_iter()
            .filter(|(id, _)| !attended.contains(id))
            .map(|(_, building)| building)
            .collect();

        let me = snapshot.players.iter().find(|p| p.id == player)?;
        let training: u32 = facts
            .training
            .iter()
            .map(|(unit, count)| info.unit_def(*unit).map_or(1, |def| def.population) * count)
            .sum();
        facts.room = me
            .population_cap
            .saturating_sub(me.population.saturating_add(training));
        facts.trade_roads = me.trade_roads.len() as u32;
        facts.rares = me.rares.len() as u32;
        facts.age = tree.get_age(&me.current_age.0).map_or(0, |age| age.order);
        facts.tracks = tree
            .library_tracks_in(&first.id)
            .map(|tech| Track {
                id: tech.id.clone(),
                line: tech.line.clone().unwrap_or_default(),
                done: me.researched_techs.contains(&tech.id),
                ordered: researching.contains(tech.id.as_str()),
            })
            .collect();
        if let Some(second) = second {
            facts.tracks_needed = second.needs_research;
            facts.second_age = second.id.clone();
        }
        facts.city_limit = info.modifiers(me, snapshot).city_limit();
        facts.stock = me.resources;
        facts.storage = me.storage;
        facts.income = me.income;
        facts.won = me.status == PlayerStatus::Won;
        Some(facts)
    }

    pub fn units_of(&self, unit: UnitType) -> u32 {
        self.units.get(&unit).copied().unwrap_or(0)
    }

    /// Those of a type, and those on their way out of a building.
    pub fn units_due(&self, unit: UnitType) -> u32 {
        self.units_of(unit) + self.training.get(&unit).copied().unwrap_or(0)
    }

    pub fn soldiers_due(&self) -> u32 {
        let training = self.training.iter().filter(|(unit, _)| unit.is_military());
        self.soldiers + training.map(|(_, count)| count).sum::<u32>()
    }

    pub fn has(&self, building: BuildingType) -> bool {
        self.buildings.contains(&building)
    }

    pub fn cities(&self) -> u32 {
        count_cities(&self.buildings)
    }

    pub fn finished_cities(&self) -> u32 {
        count_cities(&self.finished)
    }

    pub fn track(&self, line: &str) -> Option<&Track> {
        self.tracks.iter().find(|track| track.line == line)
    }

    pub fn tracks_done(&self) -> u32 {
        self.tracks.iter().filter(|track| track.done).count() as u32
    }

    /// Those done, under way or waiting their turn.
    pub fn tracks_ordered(&self) -> u32 {
        self.tracks.iter().filter(|track| !track.open()).count() as u32
    }

    /// The tracks still to order for [`Goal::Research`]: those later steps
    /// count on, and as many of the rest as the second age asks for beyond
    /// them.
    pub fn tracks_to_order(&self) -> Vec<&Track> {
        let (mut wanted, rest): (Vec<_>, Vec<_>) = self
            .tracks
            .iter()
            .filter(|track| track.open())
            .partition(|track| TRACKS.contains(&track.line.as_str()));
        let missing = self.tracks_needed.saturating_sub(self.tracks_ordered()) as usize;
        let more = missing.saturating_sub(wanted.len());
        wanted.extend(rest.into_iter().take(more));
        wanted
    }

    /// The rival's capital, for as long as it isn't the player's.
    pub fn target(&self) -> Option<RivalCapital> {
        self.rival_capital.filter(|city| !city.mine)
    }
}

fn count_cities(buildings: &[BuildingType]) -> u32 {
    let town = |b: &&BuildingType| **b == BuildingType::TownCenter;
    buildings.iter().filter(town).count() as u32
}

/// Whether `goal` is met, `now` against `before` (the facts last looked at,
/// for a goal about something that happened).
pub fn reached(goal: Goal, now: &Facts, before: Option<&Facts>) -> bool {
    match goal {
        Goal::SelectCitizens => now.citizens_selected,
        Goal::Placed(building) => now.has(building),
        Goal::Citizens(count) => now.citizens >= count,
        Goal::Soldiers(count) => now.soldiers >= count,
        // With nothing of theirs left, there is nothing more to bring down.
        Goal::RivalFalls => {
            now.rivals.is_empty()
                || before
                    .is_some_and(|before| before.rivals.iter().any(|id| !now.present.contains(id)))
        }
        Goal::Research => now.tracks_to_order().is_empty(),
        Goal::Scholars(count) => now.units_of(UnitType::Scholar) >= count,
        Goal::Exploring => now.exploring,
        Goal::Age(age) => now.age >= age,
        Goal::Cities(count) => now.cities() >= count,
        Goal::Gold => now.stock.gold > 0,
        Goal::Rare => now.rares > 0,
        Goal::TradeRoad => now.trade_roads > 0,
        Goal::Rally => now.rally,
        Goal::Army(army) => army
            .iter()
            .all(|(unit, count)| now.units_of(*unit) >= *count),
        Goal::March(count) => now.marched >= count || now.target().is_none(),
        Goal::CapitalTaken => now.target().is_none(),
        Goal::Victory => now.won,
    }
}
