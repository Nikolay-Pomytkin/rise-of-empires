//! What the next match begins with, fetched while the player is in the menus.
//!
//! A match asks for some two hundred files as it begins, and is held until
//! the first of them are here. The line is idle while the player looks at the
//! menu, so they come then, a few at a time, and make way for whatever the
//! menu itself asks for. They only go into the browser's cache: when the
//! match asks for them, it gets them from there. Nothing is unpacked, and
//! nothing stays in the game's memory.
//!
//! Which match comes next is known well enough. Someone new is offered the
//! tutorial, and a quick battle is rolled before it is asked for
//! ([`GameSetupData::next_quick_battle`]). Any other match shares a good part
//! of the files. A player whose browser asks to save data gets none early.

use std::collections::{HashSet, VecDeque};

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext, LoadState};
use bevy::prelude::*;
use shared::{Biome, BuildingType, Culture, GameMap, LeaderId, MapKind, Opening};

use super::line;
use crate::game_state::{GameSetupData, GameState};
use crate::render::ArtAssets;
use crate::settings::Settings;

/// Enough to keep the line busy, and few enough that whatever the player
/// waits for next has most of it.
const AT_ONCE: usize = 6;

/// A file that is in the browser's cache now.
#[derive(Asset, TypePath)]
struct Fetched;

/// Reads any file and keeps nothing of it. The asset server finds it by the
/// type asked for, so it takes none from another loader.
#[derive(Default, TypePath)]
struct FetchedLoader;

impl AssetLoader for FetchedLoader {
    type Asset = Fetched;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(
        &self,
        _: &mut dyn Reader,
        _: &(),
        _: &mut LoadContext<'_>,
    ) -> Result<Fetched, std::io::Error> {
        Ok(Fetched)
    }
}

/// What the next match depends on, to see when it is another one.
#[derive(Clone, Copy, PartialEq)]
struct Next {
    tutorial: bool,
    quick_battle: Option<(u64, usize)>,
    map: MapKind,
    opening: Opening,
    opponents: u8,
}

impl Next {
    fn of(setup: &GameSetupData, settings: &Settings) -> Self {
        Self {
            tutorial: !settings.tutorial_offered,
            quick_battle: setup.rolled.as_ref().map(|rolled| rolled.preload_key()),
            map: setup.map,
            opening: setup.opening,
            opponents: setup.ai_opponents,
        }
    }
}

#[derive(Resource, Default)]
struct Ahead {
    next: Option<Next>,
    /// The files to fetch, soonest first.
    waiting: VecDeque<String>,
    /// The match they are for, until its map is made to see what else it
    /// needs. That takes a moment, so it waits until its files have a turn.
    unmade: Option<GameSetupData>,
    /// Every file asked for so far.
    asked: HashSet<String>,
    coming: Vec<Handle<Fetched>>,
}

impl Ahead {
    /// Plan for the match that comes next now.
    fn plan(
        &mut self,
        setup: &mut GameSetupData,
        settings: &Settings,
        empires: &sim::EmpireData,
        art: &ArtAssets,
    ) {
        let next = if settings.tutorial_offered {
            setup.next_quick_battle(empires)
        } else {
            let mut tutorial = setup.clone();
            tutorial.start_tutorial(0);
            tutorial
        };
        self.next = Some(Next::of(setup, settings));
        self.waiting = art.town_files(culture(&next, empires)).into();
        self.unmade = Some(next);
    }

    /// The next file to ask for, if there is one.
    fn pop(
        &mut self,
        settings: &Settings,
        empires: &sim::EmpireData,
        art: &ArtAssets,
    ) -> Option<String> {
        loop {
            while let Some(file) = self.waiting.pop_front() {
                if self.asked.insert(file.clone()) {
                    return Some(file);
                }
            }
            let next = self.unmade.take()?;
            let map = GameMap::for_match(
                &next.skirmish_setup(),
                next.match_seed(),
                sim::WORLD_HALF_EXTENT as i32,
            );
            let leader = next.player_setup.as_ref().map(|setup| &setup.leader);
            let culture = culture(&next, empires);
            let files = files_on(&map.biomes_present(), art, culture, leader, settings);
            self.waiting = files.into();
        }
    }
}

fn culture(setup: &GameSetupData, empires: &sim::EmpireData) -> Culture {
    let ruler = setup.player_setup.as_ref();
    let empire = ruler.and_then(|ruler| empires.get_empire(&ruler.empire));
    empire.map_or(Culture::European, |empire| empire.culture)
}

/// What a match on a map of these climates needs beside the player's town:
/// what it is held for, then what shows as it opens, then what is heard, and
/// at last what the player may build and see before long.
fn files_on(
    climates: &[Biome],
    art: &ArtAssets,
    culture: Culture,
    leader: Option<&LeaderId>,
    settings: &Settings,
) -> Vec<String> {
    let mut files = art.climate_files(climates);
    files.extend(art.builder_files(culture, settings.tutorial_offered));
    files.extend(leader.map(|leader| format!("sprites/portraits/leader_{}.png", leader.0)));
    files.extend(["sprites/doodads/shore.png", "menu/pause.png"].map(str::to_owned));
    files.extend(art.detail_files(culture, climates));
    files.extend(crate::ui::first_unit_icons(BuildingType::TownCenter));
    files.extend(crate::ui::first_build_icons());
    files.extend(crate::sound::first_files(settings));
    if settings.tutorial_offered {
        files.extend(art.work_files(culture));
    }
    files.extend(art.building_files(culture));
    files.push("sprites/combat.png".to_owned());
    files
}

/// Keep a few files coming while nothing else is.
fn fetch_ahead(
    mut ahead: ResMut<Ahead>,
    mut setup: ResMut<GameSetupData>,
    settings: Res<Settings>,
    empires: Option<Res<sim::EmpireData>>,
    art: Option<Res<ArtAssets>>,
    server: Res<AssetServer>,
) {
    let (Some(empires), Some(art)) = (empires, art) else {
        return;
    };
    let settled = |state| matches!(state, LoadState::Loaded | LoadState::Failed(_));
    let ahead = &mut *ahead;
    ahead
        .coming
        .retain(|file| !settled(server.load_state(file)));
    if !line::quiet(ahead.coming.len()) {
        return;
    }
    if ahead.next != Some(Next::of(&setup, &settings)) {
        // Nobody else need know that a die was cast.
        let setup = setup.bypass_change_detection();
        ahead.plan(setup, &settings, &empires, &art);
    }
    while ahead.coming.len() < AT_ONCE {
        let Some(file) = ahead.pop(&settings, &empires, &art) else {
            break;
        };
        ahead.coming.push(server.load(file));
    }
}

/// The match asks for its files itself.
fn stop(mut ahead: ResMut<Ahead>) {
    ahead.next = None;
    ahead.unmade = None;
    ahead.waiting.clear();
    ahead.coming.clear();
}

/// Whether the browser asks its pages to spare the player's data.
#[cfg(target_arch = "wasm32")]
pub(crate) fn saves_data() -> bool {
    let get = |from: &wasm_bindgen::JsValue, what: &str| js_sys::Reflect::get(from, &what.into());
    let asks = web_sys::window()
        .and_then(|window| get(&window.navigator(), "connection").ok())
        .and_then(|connection| get(&connection, "saveData").ok());
    asks.is_some_and(|asks| asks.is_truthy())
}

pub struct AheadPlugin;

impl Plugin for AheadPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_arch = "wasm32")]
        if saves_data() {
            return;
        }
        app.init_asset::<Fetched>()
            .init_asset_loader::<FetchedLoader>()
            .init_resource::<Ahead>()
            .add_systems(OnEnter(GameState::InGame), stop)
            .add_systems(OnEnter(GameState::Preparing), stop)
            .add_systems(
                Update,
                fetch_ahead.run_if(
                    in_state(GameState::MainMenu)
                        .or_else(in_state(GameState::GameSetup))
                        .or_else(in_state(GameState::Multiplayer))
                        .or_else(in_state(GameState::Profile)),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::load_art_assets;

    /// The menu, with the real art and its files read from disk.
    fn menu(settings: Settings) -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::state::app::StatesPlugin,
            bevy::asset::AssetPlugin::default(),
        ))
        .init_asset::<Image>()
        .init_state::<GameState>()
        .init_resource::<GameSetupData>()
        .insert_resource(settings)
        .insert_resource(sim::load_empire_data())
        .add_systems(Startup, load_art_assets)
        .add_plugins(AheadPlugin);
        // The line is one thread's own, and a page has only one.
        app.edit_schedule(Update, |schedule| {
            schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        });
        app
    }

    fn asked(app: &App) -> &HashSet<String> {
        &app.world().resource::<Ahead>().asked
    }

    fn seasoned() -> Settings {
        Settings {
            tutorial_offered: true,
            ..default()
        }
    }

    #[test]
    fn every_file_fetched_early_is_one_the_game_has() {
        let empires = sim::load_empire_data();
        let mut app = menu(seasoned());
        app.update();
        let world = app.world_mut();
        let art = world.remove_resource::<ArtAssets>().unwrap();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for empire in empires.all_empires() {
            let mut files = art.town_files(empire.culture);
            for leader in &empire.leaders {
                files.extend(files_on(
                    &Biome::ALL,
                    &art,
                    empire.culture,
                    Some(&leader.id),
                    &Settings::default(),
                ));
            }
            for file in files {
                assert!(assets.join(&file).is_file(), "no {file}");
            }
        }
    }

    #[test]
    fn the_menu_fetches_the_first_worksites_before_later_jobs() {
        let mut app = menu(seasoned());
        app.update();
        let art = app.world().resource::<ArtAssets>();
        let tutorial = files_on(
            &Biome::ALL,
            art,
            Culture::European,
            None,
            &Settings::default(),
        );
        let before_icons = tutorial.iter().take_while(|file| *file != "menu/pause.png");
        assert!(before_icons.clone().any(|path| path.contains("_fall_base")));
        assert!(before_icons.clone().any(|path| path.contains("_mine_base")));
        assert!(!before_icons.clone().any(|path| path.contains("scaffold")));
        for culture in Culture::ALL {
            let files = files_on(&Biome::ALL, art, culture, None, &seasoned());
            let at = |name: &str| files.iter().position(|file| file.contains(name)).unwrap();
            for early in [
                "_saw_base",
                "_hammer_team",
                "scaffold_foundation_2",
                "scaffold_frame_3",
            ] {
                assert!(at(early) < at("_mine_base"));
                assert!(at(early) < at("_fall_base"));
                assert_eq!(files.iter().filter(|file| file.contains(early)).count(), 1);
            }
        }
    }

    #[test]
    fn files_come_a_few_at_a_time_once_the_menu_is_there() {
        let mut app = menu(seasoned());
        for _ in 0..3 {
            app.update();
        }
        assert!(asked(&app).is_empty(), "the menu's picture comes first");
        line::open();
        app.update();
        let first = asked(&app).clone();
        assert_eq!(first.len(), AT_ONCE);
        assert!(first.iter().any(|file| file.contains("town_center")));
        let began = std::time::Instant::now();
        while asked(&app).len() < AT_ONCE * 8 {
            assert!(began.elapsed().as_secs() < 120, "they never came");
            app.update();
            assert!(app.world().resource::<Ahead>().coming.len() <= AT_ONCE);
        }
        // The match that begins asks for its files itself.
        let mut state = app.world_mut().resource_mut::<NextState<GameState>>();
        state.set(GameState::InGame);
        app.update();
        let before = asked(&app).len();
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(asked(&app).len(), before);
        assert!(app.world().resource::<Ahead>().coming.is_empty());
    }

    #[test]
    fn whatever_the_menu_asks_for_goes_first() {
        let mut app = menu(seasoned());
        app.update();
        line::open();
        // The next painting is on its way.
        let painting = bevy::tasks::block_on(line::turn("menu/rome-1080.webp"));
        app.update();
        assert!(asked(&app).is_empty());
        drop(painting);
        app.update();
        assert_eq!(asked(&app).len(), AT_ONCE);
    }

    #[test]
    fn cycling_replans_the_waiting_art_without_rolling_another_map() {
        let empires = sim::load_empire_data();
        let mut setup = GameSetupData::default();
        let settings = seasoned();
        setup.next_quick_battle(&empires);
        let before = Next::of(&setup, &settings);
        setup.quick_roll(&empires).cycle(1);
        let after = Next::of(&setup, &settings);
        assert!(before != after);
        assert_eq!(
            before.quick_battle.unwrap().0,
            after.quick_battle.unwrap().0
        );
    }

    #[test]
    fn someone_new_gets_the_tutorials_match_and_then_a_quick_battles() {
        let mut app = menu(Settings::default());
        app.update();
        line::open();
        app.update();
        // The tutorial is played as the British.
        let european = |app: &App| {
            let mut asked = asked(app).iter();
            asked.any(|file| file.contains("town_center_ancient_base"))
        };
        assert!(european(&app));
        let world = app.world_mut();
        assert!(world.resource::<GameSetupData>().rolled.is_none());
        world.resource_mut::<Settings>().tutorial_offered = true;
        let began = std::time::Instant::now();
        while app.world().resource::<GameSetupData>().rolled.is_none() {
            assert!(began.elapsed().as_secs() < 60);
            app.update();
        }
        let next = app.world().resource::<Ahead>().next.unwrap();
        assert!(!next.tutorial && next.quick_battle.is_some());
    }
}
