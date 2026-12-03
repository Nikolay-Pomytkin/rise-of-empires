//! City names. Every town center is a city, and takes its name from its
//! empire's lists (`capitals` and `cities` in `assets/data/empires/`): an
//! empire's first city is named for one of its historical capitals, and
//! each city founded after it for one of its other cities, drawn at random,
//! never twice.
//!
//! Presentation only, like the fog: the sim knows no names. Each client
//! works them out the same way from what every client knows (the match
//! seed, the town centers' ids and who leads which empire), so everyone sees
//! the same names, and a city founded later never renames an older one. A
//! city keeps the name its founder gave it when it is captured.

use std::collections::{BTreeMap, HashMap};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{BuildingType, Culture, EntityId, EntityType, PlayerId, StateHasher};

use crate::game_state::GameState;
use crate::session::{MatchRoster, SimSession};

/// Names every player's cities as their town centers appear.
pub struct CitiesPlugin;

impl Plugin for CitiesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CityNames>().add_systems(
            Update,
            update_city_names
                .after(crate::session::drive_sim)
                .run_if(in_state(GameState::InGame).or(in_state(GameState::Paused))),
        );
    }
}

/// Every town center's city name.
#[derive(Resource, Default)]
pub struct CityNames {
    by_town_center: HashMap<EntityId, String>,
    /// What the names were worked out from.
    key: Option<u64>,
    /// Who held each town center when it was first seen: its founder, whose
    /// lists name it.
    founders: BTreeMap<EntityId, PlayerId>,
    /// The match the founders are from.
    seed: Option<u64>,
}

impl CityNames {
    /// The name of the city town center `id` stands for.
    pub fn of(&self, id: EntityId) -> Option<&str> {
        self.by_town_center.get(&id).map(String::as_str)
    }
}

/// A well-mixed 64-bit hash of `x` (SplitMix64's finaliser).
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The names of one player's cities, given their town centers oldest first
/// (lowest id first): the first one of `capitals`, the rest drawn from
/// `cities` without repeats; then any capitals left over; then the first
/// city's name numbered ("Moscow 5").
pub fn name_cities(
    seed: u64,
    player: PlayerId,
    capitals: &[String],
    cities: &[String],
    town_centers: &[EntityId],
) -> Vec<String> {
    let mut capitals: Vec<&String> = capitals.iter().collect();
    let mut cities: Vec<&String> = cities.iter().collect();
    let mut names: Vec<String> = Vec::with_capacity(town_centers.len());
    for (k, id) in town_centers.iter().enumerate() {
        let roll = mix(seed ^ mix(u64::from(player.0)) ^ mix(id.0.wrapping_add(1)));
        let draw = |from: &mut Vec<&String>| {
            let i = (roll % from.len() as u64) as usize;
            from.remove(i).clone()
        };
        let name = if k == 0 && !capitals.is_empty() {
            draw(&mut capitals)
        } else if !cities.is_empty() {
            draw(&mut cities)
        } else if !capitals.is_empty() {
            draw(&mut capitals)
        } else {
            let first = names.first().map_or("City", String::as_str);
            format!("{first} {}", k + 1)
        };
        names.push(name);
    }
    names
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

/// Keep [`CityNames`] up to date with the town centers in the snapshot.
pub fn update_city_names(
    session: NonSend<SimSession>,
    roster: Res<MatchRoster>,
    empires: Res<sim::EmpireData>,
    mut names: ResMut<CityNames>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    if names.seed != Some(session.seed) {
        *names = CityNames {
            seed: Some(session.seed),
            ..CityNames::default()
        };
    }
    // Each founder's town centers, oldest first.
    let standing: Vec<(EntityId, PlayerId)> = snapshot
        .entities
        .iter()
        .filter(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter))
        .filter_map(|e| {
            e.owner
                .filter(|owner| !owner.is_neutral())
                .map(|o| (e.id, o))
        })
        .collect();
    names
        .founders
        .retain(|id, _| standing.iter().any(|(standing, _)| standing == id));
    for (id, owner) in &standing {
        names.founders.entry(*id).or_insert(*owner);
    }
    let mut by_player: BTreeMap<PlayerId, Vec<EntityId>> = BTreeMap::new();
    for (id, founder) in &names.founders {
        by_player.entry(*founder).or_default().push(*id);
    }
    let mut hasher = StateHasher::default();
    hasher.u64(session.seed);
    for (player, town_centers) in &by_player {
        hasher.u64(u64::from(player.0));
        for id in town_centers {
            hasher.u64(id.0);
        }
    }
    let key = hasher.finish();
    if names.key == Some(key) {
        return;
    }
    names.key = Some(key);
    names.by_town_center.clear();
    for (player, town_centers) in by_player {
        let seat = roster.seat(player);
        let culture = seat.map_or(Culture::default(), |seat| seat.culture);
        let Some(empire) = lists_for(seat.and_then(|s| s.empire_id.as_ref()), culture, &empires)
        else {
            continue;
        };
        let named = name_cities(
            session.seed,
            player,
            &empire.capitals,
            &empire.cities,
            &town_centers,
        );
        names
            .by_town_center
            .extend(town_centers.into_iter().zip(named));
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
