//! The files a match begins with, for whoever fetches them before it does
//! (`shipped_assets::ahead`). They come from the same definitions as the art
//! the match then asks for.

use super::*;
use crate::render::sunlight;
use crate::shipped_assets::world_image;

/// The files of a sprite, and the map of its light if it `lit`.
fn files_of(def: &SpriteDef) -> impl Iterator<Item = String> {
    let (base, team, _) = layer_paths(&def.path, false);
    std::iter::once(base).chain(team).map(world_image)
}

impl ArtAssets {
    /// What is drawn of a player who leads `culture` as a match begins: their
    /// town, and their citizens standing and walking.
    pub fn town_files(&self, culture: Culture) -> Vec<String> {
        let (town, _) = self.first_looks(culture);
        let mut files: Vec<String> = town.iter().flat_map(|def| files_of(def)).collect();
        files.extend(self.citizen_files(culture, |anim| {
            matches!(anim, CitizenAnim::Idle | CitizenAnim::Walk)
        }));
        files
    }

    /// What the first builders need besides standing and walking.
    pub fn builder_files(&self, culture: Culture, first_orders: bool) -> Vec<String> {
        let mut files = self.citizen_files(culture, |anim| {
            CitizenAnim::FIRST_ORDERS.contains(&anim)
                && !matches!(anim, CitizenAnim::Idle | CitizenAnim::Walk)
        });
        // The tutorial still waits for every job. It doesn't wait for a site.
        if !first_orders {
            files.extend(self.work_files(culture));
            return files;
        }
        let sites = self.catalog.worksites.iter().filter(|(name, _)| {
            FIRST_SITES
                .iter()
                .any(|&tiles| scaffold_keys(tiles)[..2].contains(&name.as_str()))
        });
        files.extend(sites.flat_map(|(_, def)| files_of(def)));
        files
    }

    /// Jobs beyond building, and falling. Fetch these after the first orders.
    pub fn work_files(&self, culture: Culture) -> Vec<String> {
        let mut files =
            self.citizen_files(culture, |anim| !CitizenAnim::FIRST_ORDERS.contains(&anim));
        let citizen = self.first_citizen(culture);
        let fall = citizen.and_then(|def| Some((def, casualty_clips().get(&def.sheet)?)));
        files.extend(fall.into_iter().flat_map(|(def, clip)| {
            let (base, team, _) = layer_paths(&clip_path(def, clip, "fall"), false);
            std::iter::once(base).chain(team)
        }));
        files
    }

    /// The ground, the trees and the peaks of the climates `on_map`. (The
    /// temperate ones come as the game starts.)
    pub fn climate_files(&self, on_map: &[Biome]) -> Vec<String> {
        let climates = on_map.iter().filter(|&&biome| biome != Biome::Temperate);
        climates
            .filter_map(|biome| self.catalog.biomes.get(biome))
            .flat_map(|defs| {
                let ground = defs.terrain.iter().map(|(_, path)| path);
                let details = defs.doodads.iter().map(|def| def.path.clone());
                let standing = defs.sprites.iter().flat_map(|(_, def)| files_of(def));
                let ground = ground.map(|path| world_image(path.clone()));
                ground.chain(standing).chain(details)
            })
            .collect()
    }

    /// The light on that town and on whatever stands in the climates
    /// `on_map`, and the small things that lie on every map.
    pub fn detail_files(&self, culture: Culture, on_map: &[Biome]) -> Vec<String> {
        let (town, _) = self.first_looks(culture);
        let climates = Biome::ALL
            .iter()
            .filter(|&&biome| biome == Biome::Temperate || on_map.contains(&biome))
            .filter_map(|biome| self.catalog.biomes.get(biome));
        let standing = climates.flat_map(|defs| defs.sprites.iter().map(|(_, def)| def));
        let lit = town.into_iter().chain(standing);
        let light = lit.filter_map(|def| sunlight::map_file(&def.path));
        let small = self
            .catalog
            .always
            .iter()
            .flat_map(|(_, def)| files_of(def));
        light.chain(small).collect()
    }

    /// What a player who leads `culture` can build: first what the first age
    /// lets them.
    pub fn building_files(&self, culture: Culture) -> Vec<String> {
        let (_, buildings) = self.first_looks(culture);
        buildings.iter().flat_map(|def| files_of(def)).collect()
    }

    /// The looks of the first era's buildings: the town center's, then the
    /// others'.
    fn first_looks(&self, culture: Culture) -> (Vec<&SpriteDef>, Vec<&SpriteDef>) {
        let data = sim::GameData::embedded();
        let first_age: Vec<&str> = BuildingType::ALL
            .into_iter()
            .filter(|&building| {
                let def = data.building_defs.for_type(building);
                def.is_some_and(|def| def.required_age.is_none())
            })
            .map(building_art)
            .collect();
        let mut names: Vec<String> = wanted_looks(
            &[],
            &self.catalog.bases,
            &[(culture, 1)],
            &self.era_keys,
            &self.catalog.own_era_looks,
            |name| self.catalog.looks.contains_key(name),
        )
        .into_keys()
        .collect();
        // (A farm's stages and a dockyard's turns begin with its name.)
        names.sort_by_key(|name| !first_age.iter().any(|art| name.starts_with(art)));
        let town = building_art(BuildingType::TownCenter);
        let (town, buildings): (Vec<String>, Vec<String>) = names
            .into_iter()
            .partition(|name| base_of(name, &self.era_keys) == town);
        let looks = |names: Vec<String>| {
            let looks = names.iter().map(|name| &self.catalog.looks[name]);
            looks.collect()
        };
        (looks(town), looks(buildings))
    }

    /// How a citizen of the first era is dressed.
    fn first_citizen(&self, culture: Culture) -> Option<&CitizenDef> {
        let dress = looks(
            "citizen",
            culture,
            era_key(&self.era_keys, 1),
            &self.catalog.own_era_looks,
        );
        dress
            .iter()
            .find_map(|name| self.catalog.citizens.get(name))
    }

    fn citizen_files(&self, culture: Culture, wanted: impl Fn(CitizenAnim) -> bool) -> Vec<String> {
        let Some(def) = self.first_citizen(culture) else {
            return Vec::new();
        };
        let clips = CitizenAnim::ALL.into_iter().filter(|&anim| wanted(anim));
        clips
            .filter_map(|anim| Some((anim, def.animations.get(anim.key())?)))
            .flat_map(|(anim, clip)| {
                let path = clip_path(def, clip, anim.key());
                let (base, team, silhouette) = layer_paths(&path, def.silhouette);
                [Some(base), team, silhouette]
            })
            .flatten()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .add_systems(Startup, load_art_assets);
        app.update();
        app
    }

    /// Whatever a match asks for as it opens, by the names it asks with.
    #[test]
    fn a_match_waits_for_no_file_that_is_not_listed() {
        for (culture, start) in Culture::ALL
            .into_iter()
            .flat_map(|c| [(c, StartArt::Town), (c, StartArt::FirstOrders)])
        {
            let mut app = art_app();
            let world = app.world_mut();
            let server = world.resource::<AssetServer>().clone();
            let mut layouts = Assets::<TextureAtlasLayout>::default();
            let mut art = world.remove_resource::<ArtAssets>().unwrap();
            // The temperate climate has come with the menu.
            art.load_biomes(&[], &server);
            art.pending.clear();
            let on_map = [Biome::Temperate, Biome::Winter, Biome::Desert];
            let town = art.town_files(culture);
            let listed: HashSet<String> = town
                .iter()
                .cloned()
                .chain(art.climate_files(&on_map))
                .chain(art.builder_files(culture, start == StartArt::FirstOrders))
                .collect();
            let later: HashSet<String> = art.building_files(culture).into_iter().collect();

            art.load_looks(&[(culture, 1)], &[1], start, &server, &mut layouts);
            art.load_biomes(&on_map, &server);
            let mut waits = 0;
            for id in art.pending.values().flatten() {
                let image = id.typed::<Image>();
                let file = match art.sheets.path(image) {
                    Some(sheet) => sheet.to_owned(),
                    None => server.get_path(*id).unwrap().to_string(),
                };
                assert!(listed.contains(&file), "{culture:?}: {file} isn't listed");
                waits += 1;
            }
            // Nor is any listed that it doesn't wait for.
            assert!(waits >= listed.len(), "{waits} of {}", listed.len());
            assert!(town.iter().any(|file| file.contains("town_center")));
            assert!(town.iter().any(|file| file.contains("walk_base")));
            for name in &art.after_opening {
                for file in files_of(&art.catalog.looks[name]) {
                    assert!(later.contains(&file), "{culture:?}: {file} isn't listed");
                }
            }
        }
    }

    #[test]
    fn what_the_first_age_can_build_comes_before_the_rest() {
        let mut app = art_app();
        let art = app.world_mut().remove_resource::<ArtAssets>().unwrap();
        let files = art.building_files(Culture::European);
        let at = |name: &str| files.iter().position(|file| file.contains(name)).unwrap();
        assert!(at("lumber_camp") < at("castle"));
        assert!(at("farm_") < at("market"));
    }
}
