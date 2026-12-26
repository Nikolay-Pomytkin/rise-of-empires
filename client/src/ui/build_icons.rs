//! The build menu's icons: a painted emblem per building, the same for every
//! player, culture and era (`assets/sprites/build_icons/`). The browser loads
//! them on demand, with a head start for a new town's first three choices.
//! A building without one is shown by its portrait instead.

use std::collections::HashMap;

use bevy::prelude::*;
use shared::BuildingType;

use crate::render::{art_entry, ArtEntry};

/// Each building's icon, for those that have one.
#[derive(Resource, Default)]
pub struct BuildIcons(pub HashMap<BuildingType, ArtEntry<Handle<Image>>>);

impl BuildIcons {
    /// These are the workplaces the initial stockpile can pay for. Don't
    /// make them wait behind the locked choices when selecting a citizen.
    pub(crate) fn first_orders(&self) {
        #[cfg(target_arch = "wasm32")]
        if crate::shipped_assets::saves_data() {
            return;
        }
        for kind in [
            BuildingType::Farm,
            BuildingType::LumberCamp,
            BuildingType::Mine,
        ] {
            if let Some(entry) = self.0.get(&kind) {
                std::sync::LazyLock::force(entry);
            }
        }
    }
}

/// The icon's file in `sprites/build_icons/`, without `.png`; `None` for a
/// building that has none (shown by its portrait): the gate, which is laid
/// with the wall and never from the menu.
fn file_name(building: BuildingType) -> Option<&'static str> {
    Some(match building {
        BuildingType::TownCenter => "town_center",
        BuildingType::Farm => "farm",
        BuildingType::LumberCamp => "lumber_camp",
        BuildingType::Mine => "mine",
        BuildingType::OilWell => "oil_well",
        BuildingType::Granary => "granary",
        BuildingType::LumberMill => "lumber_mill",
        BuildingType::Smelter => "smelter",
        BuildingType::Market => "market",
        BuildingType::Temple => "temple",
        BuildingType::Library => "library",
        BuildingType::University => "university",
        BuildingType::Barracks => "barracks",
        BuildingType::Stable => "stable",
        BuildingType::SiegeFactory => "siege_factory",
        BuildingType::Dockyard => "dockyard",
        BuildingType::Castle => "castle",
        BuildingType::HangingGardens => "hanging_gardens",
        BuildingType::GreatLibrary => "great_library",
        BuildingType::Colossus => "colossus",
        BuildingType::GreatPyramid => "great_pyramid",
        BuildingType::TerracottaArmy => "terracotta_army",
        BuildingType::GreatWall => "great_wall",
        BuildingType::HagiaSophia => "hagia_sophia",
        BuildingType::Refinery => "refinery",
        BuildingType::TajMahal => "taj_mahal",
        BuildingType::GrandBazaar => "grand_bazaar",
        BuildingType::RoyalObservatory => "royal_observatory",
        BuildingType::Versailles => "versailles",
        BuildingType::EiffelTower => "eiffel_tower",
        BuildingType::StatueOfLiberty => "statue_of_liberty",
        BuildingType::HooverDam => "hoover_dam",
        BuildingType::Kremlin => "kremlin",
        BuildingType::HadronCollider => "hadron_collider",
        BuildingType::Cosmodrome => "cosmodrome",
        BuildingType::Wall => "wall",
        BuildingType::Airfield => "airfield",
        BuildingType::AntiAirGun => "anti_air_gun",
        // Laid with the wall, never from the menu.
        BuildingType::Gate => return None,
    })
}

fn path(name: &str) -> String {
    format!("sprites/build_icons/{name}.png")
}

/// The files of the icons a player in the first age finds in the build menu,
/// for whoever fetches them before a match begins (`shipped_assets::ahead`).
#[cfg(any(target_arch = "wasm32", test))]
pub fn first_files() -> Vec<String> {
    let data = sim::GameData::embedded();
    let first_age = |building: &BuildingType| {
        let def = data.building_defs.for_type(*building);
        def.is_some_and(|def| def.required_age.is_none())
    };
    let buildings = BuildingType::ALL.into_iter().filter(first_age);
    buildings.filter_map(file_name).map(path).collect()
}

pub fn load_build_icons(mut commands: Commands, server: Res<AssetServer>) {
    let icons = BuildingType::ALL
        .iter()
        .filter_map(|&building| {
            let name = file_name(building)?;
            let server = server.clone();
            Some((building, art_entry(move || server.load(path(name)))))
        })
        .collect();
    commands.insert_resource(BuildIcons(icons));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn first_icons_leave_the_rest_of_the_catalog_alone() {
        use std::sync::LazyLock;
        let icons = BuildIcons(
            BuildingType::ALL
                .into_iter()
                .map(|kind| {
                    let entry: ArtEntry<Handle<Image>> = LazyLock::new(Box::new(Handle::default));
                    (kind, entry)
                })
                .collect(),
        );
        icons.first_orders();
        for (kind, entry) in &icons.0 {
            assert_eq!(
                LazyLock::get(entry).is_some(),
                matches!(
                    *kind,
                    BuildingType::Farm | BuildingType::LumberCamp | BuildingType::Mine
                ),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn every_icon_named_is_there_and_every_file_is_named() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sprites/build_icons");
        let named: Vec<&str> = BuildingType::ALL
            .iter()
            .filter_map(|&b| file_name(b))
            .collect();
        for name in &named {
            assert!(dir.join(format!("{name}.png")).is_file(), "{name}.png");
        }
        for entry in std::fs::read_dir(&dir).unwrap() {
            let file = entry.unwrap().file_name().into_string().unwrap();
            let stem = file.strip_suffix(".png").unwrap_or(&file);
            assert!(named.contains(&stem), "{file} is not any building's icon");
        }
    }
}
