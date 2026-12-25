//! The units' icons: a painted picture per unit and tier (a Hoplite, then a
//! Pikeman…), the same for every player and culture
//! (`assets/sprites/unit_icons/`), requested on first use in the browser.
//! Each is named after its tier's name in `units.roe`. A unit without one is shown by its portrait
//! instead.

use std::collections::HashMap;

use bevy::prelude::*;
#[cfg(any(target_arch = "wasm32", test))]
use shared::BuildingType;
use shared::UnitType;

use crate::render::{art_entry, ArtEntry};

/// Each unit tier's icon, for those that have one: (unit, tier).
#[derive(Resource, Default)]
pub struct UnitIcons(pub HashMap<(UnitType, u8), ArtEntry<Handle<Image>>>);

/// The icon's file in `sprites/unit_icons/`, without `.png`: the tier's
/// name in snake case ("Machine Gunner" is `machine_gunner`,
/// "Fighter-Bomber Squadron" `fighter_bomber_squadron`).
pub(super) fn file_name(name: &str) -> String {
    name.to_lowercase().replace([' ', '-'], "_")
}

fn path(name: &str) -> String {
    format!("sprites/unit_icons/{}.png", file_name(name))
}

/// The files of the icons of what `building` trains as a match begins, for
/// whoever fetches them before it does (`shipped_assets::ahead`).
#[cfg(any(target_arch = "wasm32", test))]
pub fn first_files(building: BuildingType) -> Vec<String> {
    let data = sim::GameData::embedded();
    let def = data.building_defs.for_type(building);
    let trains = def.map_or(&[][..], |def| &def.trains);
    let first = tiers().into_iter();
    first
        .filter(|(unit, tier, _)| *tier == 1 && trains.contains(unit))
        .map(|(_, _, name)| path(&name))
        .collect()
}

/// Every unit tier there is, with its name.
fn tiers() -> Vec<(UnitType, u8, String)> {
    sim::GameData::embedded()
        .unit_defs
        .units
        .iter()
        .map(|def| (def.unit_type, def.tier, def.name.clone()))
        .collect()
}

pub fn load_unit_icons(mut commands: Commands, server: Res<AssetServer>) {
    let icons = tiers()
        .into_iter()
        .map(|(unit, tier, name)| {
            let path = path(&name);
            let server = server.clone();
            ((unit, tier), art_entry(move || server.load(path)))
        })
        .collect();
    commands.insert_resource(UnitIcons(icons));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn every_tier_has_an_icon_and_every_icon_a_tier() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sprites/unit_icons");
        let named: Vec<String> = tiers().iter().map(|(_, _, name)| file_name(name)).collect();
        for name in &named {
            assert!(dir.join(format!("{name}.png")).is_file(), "{name}.png");
        }
        for entry in std::fs::read_dir(&dir).unwrap() {
            let file = entry.unwrap().file_name().into_string().unwrap();
            let stem = file.strip_suffix(".png").unwrap_or(&file);
            assert!(
                named.iter().any(|n| n == stem),
                "{file} is not any unit's icon"
            );
        }
    }
}
