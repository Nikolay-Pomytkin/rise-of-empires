//! City growth and names. Each city takes its name from its
//! empire's lists (`capitals` and `cities` in `assets/data/empires/`): an
//! empire's first city is named for one of its historical capitals, and
//! each city founded after it for one of its other cities, drawn at random,
//! never twice.
//!
//! Presentation only, like the fog: the sim knows no names. Each client
//! works them out the same way from what every client knows (the match
//! seed, the town centers' ids as they appear and who leads which empire),
//! so everyone sees the same names. A city keeps its name for the rest of
//! the match: one founded later, or one lost, never renames another, and a
//! captured city keeps the name its founder gave it.

use std::collections::{BTreeMap, HashMap};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{BuildingType, Culture, EntityId, EntityType, PlayerId, StateHasher};

use crate::game_state::GameState;
use crate::session::{MatchRoster, SimSession};

/// Growth is derived from the current snapshot, including when seeking a replay.
/// A city keeps its id, production queue and five-tile lot at every size.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CitySize {
    #[default]
    Small,
    Large,
    Major,
}

impl CitySize {
    const LARGE_TYPES: usize = 5;
    const MAJOR_TYPES: usize = 9;

    /// Ages and art eras differ. Enlightenment already uses Industrial art.
    pub fn unlocked(tree: &sim::TechTree, age: &str) -> Self {
        if tree.age_reached(age, "industrial_age") {
            Self::Major
        } else if tree.age_reached(age, "medieval_age") {
            Self::Large
        } else {
            Self::Small
        }
    }

    pub fn with_types(self, types: usize) -> Self {
        match self {
            Self::Major if types >= Self::MAJOR_TYPES => Self::Major,
            Self::Major | Self::Large if types >= Self::LARGE_TYPES => Self::Large,
            _ => Self::Small,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "Small City",
            Self::Large => "Large City",
            Self::Major => "Major City",
        }
    }

    pub fn art(self) -> &'static str {
        match self {
            Self::Small => "town_center",
            Self::Large => "town_center_large",
            Self::Major => "town_center_major",
        }
    }

    pub(crate) fn next(self) -> Option<(Self, &'static str, usize)> {
        match self {
            Self::Small => Some((Self::Large, "Medieval", Self::LARGE_TYPES)),
            Self::Large => Some((Self::Major, "Industrial", Self::MAJOR_TYPES)),
            Self::Major => None,
        }
    }

    pub fn progress(self, types: usize) -> String {
        let Some((next, age, goal)) = self.next() else {
            return format!("{types} distinct building types");
        };
        if types >= goal {
            format!("Reach the {age} Age for a {}", next.name())
        } else {
            format!("{types}/{goal} types for {} · {age} Age", next.name())
        }
    }
}

/// Names every player's cities as they appear.
pub struct CitiesPlugin;

impl Plugin for CitiesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CityNames>().add_systems(
            Update,
            update_city_names
                .after(crate::session::drive_sim)
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        );
        // Out of a match, nothing is named.
        for state in [
            GameState::MainMenu,
            GameState::PlayMenu,
            GameState::Multiplayer,
            GameState::GameSetup,
        ] {
            app.add_systems(OnEnter(state), reset_city_names);
        }
    }
}

/// Every town center's city name, for the match.
#[derive(Resource, Default)]
pub struct CityNames {
    /// Every town center named this match, lost ones too (an id is never
    /// used twice).
    by_town_center: HashMap<EntityId, String>,
    /// Each player's names still to give.
    pools: BTreeMap<PlayerId, CityPool>,
    /// Every town center named, in the order they were, with its owner
    /// then: all a save needs to give every city its name back.
    order: Vec<(EntityId, PlayerId)>,
    /// The match the names belong to: its seed, and who leads which empire.
    key: Option<u64>,
}

fn reset_city_names(mut names: ResMut<CityNames>) {
    *names = CityNames::default();
}

/// One player's names: the capitals and other cities not given yet, and
/// those given, oldest first.
#[derive(Clone, Debug, Default)]
pub struct CityPool {
    capitals: Vec<String>,
    cities: Vec<String>,
    given: Vec<String>,
}

impl CityPool {
    pub fn new(capitals: &[String], cities: &[String]) -> Self {
        Self {
            capitals: capitals.to_vec(),
            cities: cities.to_vec(),
            given: Vec::new(),
        }
    }

    /// The name for `player`'s next city, at town center `id`: their first
    /// one of the capitals, the rest drawn from the other cities without
    /// repeats; then any capitals left over; then the first city's name
    /// numbered ("Moscow 5").
    pub fn next(&mut self, seed: u64, player: PlayerId, id: EntityId) -> String {
        let k = self.given.len();
        let roll = mix(seed ^ mix(u64::from(player.0)) ^ mix(id.0.wrapping_add(1)));
        let draw = |from: &mut Vec<String>| {
            let i = (roll % from.len() as u64) as usize;
            from.remove(i)
        };
        let name = if k == 0 && !self.capitals.is_empty() {
            draw(&mut self.capitals)
        } else if !self.cities.is_empty() {
            draw(&mut self.cities)
        } else if !self.capitals.is_empty() {
            draw(&mut self.capitals)
        } else {
            let first = self.given.first().map_or("City", String::as_str);
            format!("{first} {}", k + 1)
        };
        self.given.push(name.clone());
        name
    }
}

impl CityNames {
    /// The name of the city town center `id` stands for.
    pub fn of(&self, id: EntityId) -> Option<&str> {
        self.by_town_center.get(&id).map(String::as_str)
    }

    /// Every town center named, in the order they were, with its owner
    /// then.
    pub fn named_in_order(&self) -> &[(EntityId, PlayerId)] {
        &self.order
    }

    /// The names of a match carried on from a save: every town center in
    /// `order` named again as it was, so those founded later go on from
    /// where the names had got to.
    pub fn resume(
        &mut self,
        seed: u64,
        roster: &MatchRoster,
        empires: &sim::EmpireData,
        order: &[(EntityId, PlayerId)],
    ) {
        *self = Self {
            key: Some(match_key(seed, roster)),
            ..Self::default()
        };
        for &(id, owner) in order {
            self.name(seed, roster, empires, id, owner);
        }
    }

    /// Name town center `id`, which `owner` has, if it has no name yet.
    fn name(
        &mut self,
        seed: u64,
        roster: &MatchRoster,
        empires: &sim::EmpireData,
        id: EntityId,
        owner: PlayerId,
    ) {
        if self.by_town_center.contains_key(&id) {
            return;
        }
        let pool = match self.pools.get_mut(&owner) {
            Some(pool) => pool,
            None => {
                let seat = roster.seat(owner);
                let culture = seat.map_or(Culture::default(), |seat| seat.culture);
                let Some(empire) =
                    lists_for(seat.and_then(|s| s.empire_id.as_ref()), culture, empires)
                else {
                    return;
                };
                self.pools
                    .entry(owner)
                    .or_insert_with(|| CityPool::new(&empire.capitals, &empire.cities))
            }
        };
        let name = pool.next(seed, owner, id);
        self.by_town_center.insert(id, name);
        self.order.push((id, owner));
    }
}

/// What tells one match's names from another's: the seed, and who leads
/// which empire.
fn match_key(seed: u64, roster: &MatchRoster) -> u64 {
    let mut hasher = StateHasher::default();
    hasher.u64(seed);
    for seat in &roster.seats {
        hasher.u8(seat.player.0);
        hasher.option(seat.empire_id.as_ref(), |h, id| h.str(&id.0));
        hasher.str(seat.culture.key());
    }
    hasher.finish()
}

/// A well-mixed 64-bit hash of `x` (SplitMix64's finaliser).
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The names of one player's cities, given their town centers in the order
/// they were founded ([`CityPool::next`] for each).
#[cfg(test)]
fn name_cities(
    seed: u64,
    player: PlayerId,
    capitals: &[String],
    cities: &[String],
    town_centers: &[EntityId],
) -> Vec<String> {
    let mut pool = CityPool::new(capitals, cities);
    town_centers
        .iter()
        .map(|&id| pool.next(seed, player, id))
        .collect()
}

/// The lists a player's cities are named from: their empire's, or, for a
/// player who leads none, the first empire of their culture's.
fn lists_for<'a>(
    empire: Option<&shared::EmpireId>,
    culture: Culture,
    empires: &'a sim::EmpireData,
) -> Option<&'a shared::EmpireDef> {
    empire.and_then(|id| empires.get_empire(id)).or_else(|| {
        let mut all = empires.all_empires();
        all.sort_by(|a, b| a.id.0.cmp(&b.id.0));
        all.into_iter().find(|empire| empire.culture == culture)
    })
}

/// Name each town center the first time it appears in a snapshot (in id
/// order, so the oldest first), and keep the names for the match.
pub fn update_city_names(
    session: NonSend<SimSession>,
    roster: Res<MatchRoster>,
    empires: Res<sim::EmpireData>,
    mut names: ResMut<CityNames>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    // A new match, or the empires settled after the first snapshot: start
    // over.
    let key = match_key(session.seed, &roster);
    if names.key != Some(key) {
        *names = CityNames {
            key: Some(key),
            ..CityNames::default()
        };
    }
    for entity in &snapshot.entities {
        let (EntityType::Building(BuildingType::TownCenter), Some(owner)) =
            (entity.entity_type, entity.owner)
        else {
            continue;
        };
        if owner.is_neutral() || names.by_town_center.contains_key(&entity.id) {
            continue;
        }
        // (Bypassing change detection would gain nothing: a new name is a
        // change.)
        names.name(session.seed, &roster, &empires, entity.id, owner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    fn ids(ids: &[u64]) -> Vec<EntityId> {
        ids.iter().map(|&id| EntityId::new(id)).collect()
    }

    #[test]
    fn the_first_city_is_a_capital_and_the_rest_never_repeat() {
        let capitals = strings(&["Moscow", "Vladimir"]);
        let cities = strings(&["Novgorod", "Pskov", "Tver", "Kazan"]);
        let names = name_cities(7, PlayerId(1), &capitals, &cities, &ids(&[3, 40, 77, 91]));
        assert!(capitals.contains(&names[0]), "{names:?}");
        for name in &names[1..] {
            assert!(cities.contains(name), "{names:?}");
        }
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "{names:?}");
    }

    #[test]
    fn the_same_match_names_the_same_cities() {
        let capitals = strings(&["Kyoto", "Nara", "Edo"]);
        let cities = strings(&["Osaka", "Sakai", "Sendai", "Hakata", "Himeji"]);
        let a = name_cities(99, PlayerId(2), &capitals, &cities, &ids(&[5, 60, 61]));
        let b = name_cities(99, PlayerId(2), &capitals, &cities, &ids(&[5, 60, 61]));
        assert_eq!(a, b);
        // A city founded later leaves the older ones their names.
        let c = name_cities(99, PlayerId(2), &capitals, &cities, &ids(&[5, 60, 61, 200]));
        assert_eq!(c[..3], a[..]);
        // Other seeds pick other capitals, so starts aren't always the same.
        let firsts: std::collections::BTreeSet<String> = (0..40)
            .map(|seed| name_cities(seed, PlayerId(2), &capitals, &cities, &ids(&[5]))[0].clone())
            .collect();
        assert!(firsts.len() > 1, "{firsts:?}");
    }

    #[test]
    fn losing_a_city_renames_no_other() {
        let capitals = strings(&["Moscow", "Vladimir"]);
        let cities = strings(&["Novgorod", "Pskov", "Tver", "Kazan"]);
        let mut pool = CityPool::new(&capitals, &cities);
        let first: Vec<String> = [3, 40, 77]
            .map(|id| pool.next(7, PlayerId(1), EntityId::new(id)))
            .to_vec();
        // Whatever becomes of those three (the capital may fall), the next
        // city takes a name not given yet: names are only ever given, never
        // handed back or moved, so the others keep theirs.
        let later = pool.next(7, PlayerId(1), EntityId::new(91));
        assert!(!first.contains(&later), "{first:?} {later}");
        assert!(
            cities.contains(&later),
            "a later city is never a capital: {later}"
        );
        assert_eq!(
            name_cities(7, PlayerId(1), &capitals, &cities, &ids(&[3, 40, 77])),
            first
        );
    }

    #[test]
    fn running_out_of_names_falls_back_to_capitals_then_numbers() {
        let capitals = strings(&["Athens", "Sparta"]);
        let cities = strings(&["Corinth"]);
        let names = name_cities(1, PlayerId(1), &capitals, &cities, &ids(&[1, 2, 3, 4]));
        assert!(capitals.contains(&names[0]));
        assert_eq!(names[1], "Corinth");
        assert!(capitals.contains(&names[2]) && names[2] != names[0]);
        assert_eq!(names[3], format!("{} 4", names[0]));
    }

    #[test]
    fn every_empire_has_capitals_and_cities() {
        let empires = sim::load_empire_data();
        for empire in empires.all_empires() {
            assert!(
                !empire.capitals.is_empty(),
                "{} has no capitals",
                empire.name
            );
            assert!(empire.cities.len() >= 8, "{} has few cities", empire.name);
            for name in empire.capitals.iter().chain(&empire.cities) {
                assert_eq!(
                    empire
                        .capitals
                        .iter()
                        .chain(&empire.cities)
                        .filter(|other| *other == name)
                        .count(),
                    1,
                    "{} lists {name} twice",
                    empire.name
                );
            }
        }
    }
}
