//! The pictures of everything there is to research: the ages, the
//! technologies and the gates' fittings (`assets/sprites/tech_icons/`),
//! requested on first use in the browser. Each is named after what it
//! shows. A unit's upgrades have none: the new unit's own icon stands for
//! them.

use std::collections::HashMap;

use bevy::prelude::*;
use shared::{Effect, GateUpgrade};

use crate::render::{art_entry, ArtEntry};

/// Each picture, by the name of what it shows ([`file_name`]).
#[derive(Resource, Default)]
pub struct TechIcons(HashMap<String, ArtEntry<Handle<Image>>>);

impl TechIcons {
    /// The picture of the age, technology or fitting called `name`.
    pub fn of(&self, name: &str) -> Option<Handle<Image>> {
        self.0
            .get(&file_name(name))
            .map(|image| Handle::clone(image))
    }
}

/// The picture's file in `sprites/tech_icons/`, without `.png`: the name in
/// snake case ("Joint-Stock Companies" is `joint_stock_companies`).
fn file_name(name: &str) -> String {
    // Each final project carries its track's Information Age portrait.
    let name = match name {
        "Strategic Shield" => "Combined Arms",
        "World Federation" => "Digital Government",
        "Global Prosperity" => "Global Markets",
        "Automation" => "Computers",
        other => other,
    };
    name.to_lowercase().replace([' ', '-'], "_")
}

/// Everything with a picture, by name.
fn names() -> Vec<String> {
    let tree = sim::GameData::embedded().tech_tree;
    let upgrades = |effect: &Effect| matches!(effect, Effect::UnitUpgrade { .. });
    let ages = tree.ages.iter().map(|age| age.name.clone());
    let techs = tree
        .techs
        .iter()
        .filter(|tech| !tech.effects.iter().any(upgrades))
        .map(|tech| tech.name.clone());
    let fittings = GateUpgrade::ALL.map(|fitting| fitting.label().to_owned());
    ages.chain(techs).chain(fittings).collect()
}

pub fn load_tech_icons(mut commands: Commands, server: Res<AssetServer>) {
    let icons = names()
        .into_iter()
        .map(|name| {
            let file = file_name(&name);
            let path = format!("sprites/tech_icons/{file}.png");
            let server = server.clone();
            (file, art_entry(move || server.load(path)))
        })
        .collect();
    commands.insert_resource(TechIcons(icons));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn everything_researched_has_a_picture_and_every_picture_shows_something() {
        let sprites = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sprites");
        let dir = sprites.join("tech_icons");
        let named: Vec<String> = names().iter().map(|name| file_name(name)).collect();
        for name in &named {
            let file = dir.join(format!("{name}.png"));
            assert!(file.is_file(), "nothing to show for {name}: no {file:?}");
        }
        // What isn't named here is a unit's upgrade: the new unit's icon.
        let data = sim::GameData::embedded();
        for tech in &data.tech_tree.techs {
            let upgrade = tech.effects.iter().find_map(|effect| match effect {
                Effect::UnitUpgrade { unit, tier } => Some((*unit, *tier)),
                _ => None,
            });
            let Some((unit, tier)) = upgrade else {
                assert!(named.contains(&file_name(&tech.name)), "{}", tech.id);
                continue;
            };
            let unit = data.unit_defs.for_tier(unit, tier).unwrap();
            let icon = super::super::unit_icons::file_name(&unit.name);
            let file = sprites.join(format!("unit_icons/{icon}.png"));
            assert!(
                file.is_file(),
                "nothing to show for {}: no {file:?}",
                tech.id
            );
        }
        for entry in std::fs::read_dir(&dir).unwrap() {
            let file = entry.unwrap().file_name().into_string().unwrap();
            let stem = file.strip_suffix(".png").unwrap_or(&file);
            assert!(named.iter().any(|n| n == stem), "{file} shows nothing");
        }
    }
}
