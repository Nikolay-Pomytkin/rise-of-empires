//! What each step asks for, and the whole tutorial played on its own map by
//! ordinary commands: that every part can be done, that nothing a player
//! does strands them, and how long it takes.

use std::collections::BTreeSet;
use std::time::Duration;

use super::super::command_card;
use super::facts::{RivalCapital, Track};
use super::steps::{ARMY, MARCHED, TRACKS};
use super::town::Town;
use super::*;

mod guidance;

/// How fast a player reads the cards, in words a second (180 a minute), and
/// how long they then take to find what to click, in seconds.
const WORDS_A_SECOND: f32 = 3.0;
const FINDING_IT: f32 = 12.0;

/// The setup the main menu starts `part` with.
fn setup(part: usize) -> GameSetupData {
    let mut setup = GameSetupData::default();
    setup.start_tutorial(part);
    setup
}

/// The match it begins, with its town if it is a later part.
fn begun(part: usize) -> SimSession {
    let setup = setup(part);
    if part == 0 {
        let mut session = SimSession::default();
        session.start_skirmish(20, setup.match_seed(), &setup.skirmish_setup());
        return session;
    }
    let mut town = Town::new(&setup);
    assert!(town.build(Duration::MAX));
    town.into_match()
}

/// A match of the tutorial: the sim, the tutorial that watches it, and the
/// player's selection.
struct Play {
    session: SimSession,
    tutorial: Tutorial,
    selected: Vec<EntityId>,
    /// The step the army was last given orders for, and when.
    marching: Option<(usize, u64)>,
    /// Whether the player reads every card before they do what it says.
    reads: bool,
}

impl Play {
    /// The match as the main menu starts it from `part`, its opening card
    /// put away.
    fn start(part: usize) -> Self {
        let session = begun(part);
        let mut tutorial = Tutorial::default();
        tutorial.begin(part, &session);
        assert!(tutorial.holds());
        tutorial.phase = Phase::Goals;
        Self {
            session,
            tutorial,
            selected: Vec::new(),
            marching: None,
            reads: false,
        }
    }

    fn seconds(&self) -> f32 {
        self.session.tick() as f32 / self.session.tick_rate as f32
    }

    fn facts(&self) -> Facts {
        Facts::of(&self.session, &self.selected).expect("a match")
    }

    fn goal(&self) -> Goal {
        self.tutorial.goal().expect("a step to do")
    }

    /// One tick, as the client runs it and then looks at the snapshot.
    fn tick(&mut self) {
        town::run(&mut self.session, 1);
        self.tutorial.watch(&mut self.session, &self.selected);
    }

    fn wait(&mut self, seconds: u32) {
        for _ in 0..seconds * self.session.tick_rate {
            self.tick();
        }
    }

    fn mine(&self, wanted: impl Fn(EntityType) -> bool) -> Vec<EntityId> {
        let snapshot = self.session.current.as_ref().expect("a match");
        let mine = |e: &&shared::EntitySnapshot| {
            e.owner == Some(self.session.player) && wanted(e.entity_type)
        };
        snapshot
            .entities
            .iter()
            .filter(mine)
            .map(|e| e.id)
            .collect()
    }

    fn army(&self) -> Vec<EntityId> {
        self.mine(|kind| matches!(kind, EntityType::Unit(unit) if unit.is_military()))
    }

    fn building(&self, building: BuildingType) -> EntityId {
        self.mine(|kind| kind == EntityType::Building(building))[0]
    }

    fn away_from_home(&self) -> usize {
        let (x, z) = town::capital(&self.session).expect("a match");
        let snapshot = self.session.current.as_ref().expect("a match");
        let army = self.army();
        let away = |e: &&shared::EntitySnapshot| {
            army.contains(&e.id) && shared::distance(e.position[0], e.position[2], x, z) > HOME
        };
        snapshot.entities.iter().filter(away).count()
    }

    /// A developer's grant, for a test that needs more than a player has.
    fn grant(&mut self, amount: u32) {
        let resources = ResourceBundle::splat(amount);
        self.session
            .enqueue(GameCommand::GrantResources { resources });
    }

    fn queue(&mut self, building: BuildingType, unit_type: UnitType) {
        let building = self.building(building);
        self.session.enqueue(GameCommand::QueueUnit {
            building,
            unit_type,
        });
    }

    fn rivals_capital(&self) -> EntityId {
        let players = &self.session.current.as_ref().expect("a match").players;
        let rival = players.iter().find(|p| p.id != self.session.player);
        rival.and_then(|p| p.capital).expect("a rival")
    }

    /// Spend everything there is on farms, barracks and soldiers.
    fn squander(&mut self) {
        for _ in 0..12 {
            let stock = self.facts().stock;
            let barracks = self.facts().finished.contains(&BuildingType::Barracks);
            let building = if stock.stone >= 50 {
                BuildingType::Barracks
            } else {
                BuildingType::Farm
            };
            if let Some((x, z)) = town::ground_near(&self.session, building, (12.0, -12.0)) {
                self.session.enqueue(GameCommand::Build {
                    builders: Vec::new(),
                    building_type: building,
                    grid_x: shared::tile_grid_step(x),
                    grid_z: shared::tile_grid_step(z),
                });
            }
            if barracks && self.facts().room > 30 {
                self.queue(BuildingType::Barracks, UnitType::Infantry);
            } else {
                self.queue(BuildingType::TownCenter, UnitType::Citizen);
            }
            town::run(&mut self.session, 1);
        }
    }

    /// Every citizen gone, and those on their way too.
    fn lose_every_citizen(&mut self) {
        loop {
            let entities = town::citizens(&self.session);
            self.session.enqueue(GameCommand::Delete { entities });
            town::run(&mut self.session, 1);
            let facts = self.facts();
            if facts.units_due(UnitType::Citizen) == 0 {
                break;
            }
        }
    }

    /// What a player who knows the game orders for the current step: what a
    /// town needs, and what the army does.
    fn orders(&mut self) -> Vec<GameCommand> {
        let Some(goal) = self.tutorial.goal() else {
            return Vec::new();
        };
        if goal == Goal::SelectCitizens {
            self.selected = town::citizens(&self.session);
        }
        let facts = self.facts();
        let train = |goal| town::orders(goal, &facts, &self.session);
        // As the card says when they are gone.
        if facts.citizens == 0 {
            return train(Goal::Citizens(1));
        }
        let needed = match goal {
            Goal::RivalFalls => 3,
            Goal::March(_) | Goal::CapitalTaken => MARCHED,
            _ => 0,
        };
        if facts.soldiers < needed && !(goal == Goal::CapitalTaken && facts.soldiers > 4) {
            return train(Goal::Soldiers(needed));
        }
        let orders = town::orders(goal, &facts, &self.session);
        let (tick, step) = (self.session.tick(), self.tutorial.step);
        let fresh = self
            .marching
            .is_none_or(|(at, since)| at != step || tick - since >= 200);
        let Some(city) = facts.rival_capital.filter(|_| fresh) else {
            return orders;
        };
        let entities = self.army();
        let order = match goal {
            Goal::RivalFalls => GameCommand::AttackMove {
                entities,
                target_x: city.at.0,
                target_z: city.at.1,
            },
            // Just short of the border.
            Goal::March(_) => GameCommand::AttackMove {
                entities,
                target_x: city.at.0 - 22.0,
                target_z: city.at.1 - 22.0,
            },
            Goal::CapitalTaken => {
                // Those not there yet, once they have had time to be.
                let snapshot = self.session.current.as_ref().expect("a match");
                let far = |e: &&shared::EntitySnapshot| {
                    let (x, z) = (e.position[0], e.position[2]);
                    entities.contains(&e.id) && shared::distance(x, z, city.at.0, city.at.1) > 38.0
                };
                let late: Vec<EntityId> =
                    snapshot.entities.iter().filter(far).map(|e| e.id).collect();
                if late.len() > 2 {
                    GameCommand::AttackMove {
                        entities: late,
                        target_x: city.at.0 - 22.0,
                        target_z: city.at.1 - 22.0,
                    }
                } else {
                    let target = self.rivals_capital();
                    GameCommand::Attack { entities, target }
                }
            }
            _ => return orders,
        };
        self.marching = Some((step, tick));
        vec![order]
    }

    /// How long a player who reads the cards takes to act on the current
    /// one, in seconds.
    fn reading(&self) -> f32 {
        let step = &STEPS[self.tutorial.step];
        let words = |text: &str| text.split_whitespace().count() as f32;
        let words = words(step.title) + words(&step.instruction.concat()) + words(step.text);
        words / WORDS_A_SECOND + FINDING_IT
    }

    /// Play on, looking at the match four times a second, until `done` or
    /// for `seconds` at most. Returns whether it came to that.
    fn play_until(&mut self, seconds: u32, done: impl Fn(&Self) -> bool) -> bool {
        let mut from = (usize::MAX, 0.0);
        for tick in 0..seconds * self.session.tick_rate {
            if done(self) {
                return true;
            }
            if self.reads && self.tutorial.goal().is_some() && from.0 != self.tutorial.step {
                from = (self.tutorial.step, self.seconds() + self.reading());
            }
            if tick % 5 == 0 && self.seconds() >= from.1 {
                for order in self.orders() {
                    self.session.enqueue(order);
                }
            }
            self.tick();
        }
        done(self)
    }

    /// Play until the step for `goal` is the one to do.
    fn play_to(&mut self, goal: Goal) {
        let passed = self.play_until(600, |play| {
            play.tutorial.phase != Phase::Goals || play.tutorial.goal() == Some(goal)
        });
        assert!(passed && self.tutorial.goal() == Some(goal), "{goal:?}");
    }

    /// Play the current step, which mustn't take longer than `seconds`.
    fn play_step(&mut self, seconds: u32) {
        let step = self.tutorial.step;
        let passed = self.play_until(seconds, |play| {
            play.tutorial.phase != Phase::Goals || play.tutorial.step > step
        });
        let facts = self.tutorial.seen.as_ref().map(|(_, facts)| Facts {
            present: Default::default(),
            ..facts.clone()
        });
        assert!(passed, "stuck on {}: {facts:?}", STEPS[step].title);
    }

    /// Play the steps left of this part. Returns the seconds it took.
    fn play_part(&mut self) -> f32 {
        let (part, begun) = (self.tutorial.part, self.seconds());
        while self.tutorial.phase == Phase::Goals {
            let (step, at) = (self.tutorial.step, self.seconds());
            self.play_step(300);
            println!("  {}: {:.0} s", STEPS[step].title, self.seconds() - at);
        }
        let took = self.seconds() - begun;
        println!("{}: {took:.0} s", PARTS[part].name);
        took
    }

    /// Play the parts from here on to the end of the match, going on in it
    /// after each. Returns the seconds each took.
    fn play_on(&mut self) -> Vec<f32> {
        let mut took = Vec::new();
        for part in self.tutorial.part..PARTS.len() {
            assert_eq!(self.tutorial.part, part);
            took.push(self.play_part());
            if part + 1 < PARTS.len() {
                assert_eq!(self.tutorial.phase, Phase::Finished);
                assert!(self.tutorial.holds());
                self.tutorial.next_part();
            }
        }
        assert_eq!(self.tutorial.phase, Phase::Over);
        assert!(self.facts().won);
        took
    }
}

/// A town as the steps of the later parts find it.
fn facts() -> Facts {
    let track = |line: &str| Track {
        id: format!("{line}_1"),
        line: line.to_owned(),
        ..Track::default()
    };
    Facts {
        citizens: 6,
        units: [(UnitType::Citizen, 6)].into(),
        room: 20,
        age: 1,
        tracks: ["military", "civic", "commerce", "science"]
            .map(track)
            .into(),
        tracks_needed: 3,
        second_age: "second".to_owned(),
        city_limit: 1,
        buildings: vec![BuildingType::TownCenter],
        finished: vec![BuildingType::TownCenter],
        storage: ResourceBundle::splat(500),
        rivals: [EntityId::new(9)].into(),
        rival_capital: Some(RivalCapital {
            at: (100.0, 100.0),
            mine: false,
            health: 1.0,
            settles_in: None,
        }),
        ..Facts::default()
    }
}

#[test]
fn the_whole_tutorial_can_be_played_to_a_victory() {
    let mut play = Play::start(0);
    let basics = play.play_part();
    // The soldiers are at the rival's town, and come home for the next part.
    assert!(play.away_from_home() > 0);
    play.tutorial.next_part();
    let took = play.play_until(100, |play| play.away_from_home() == 0);
    assert!(took && !play.facts().won);

    let took = play.play_on();
    // With nobody reading, so mostly what has to be waited for.
    for (part, seconds) in PARTS.iter().zip([&[basics], &took[..]].concat()) {
        assert!(seconds < 360.0, "{} took {seconds:.0} s", part.name);
    }
}

/// The first raid is over once a defender has fallen, and the army is called
/// home with the rest of the rival's guard on its heels. The guard must turn
/// back, as nobody else defends the player's town.
#[test]
fn the_first_raid_is_not_followed_home() {
    let left = [false, true].map(|reads| {
        let mut play = Play::start(0);
        play.reads = reads;
        assert!(play.play_until(600, |play| play.tutorial.phase == Phase::Finished));
        // Two minutes of the next part: longer than it takes anyone to walk
        // from one town to the other.
        play.tutorial.next_part();
        play.play_until(120, |_| false);
        assert_eq!(play.away_from_home(), 0);
        let snapshot = play.session.current.as_ref().expect("a match");
        let (x, z) = town::capital(&play.session).expect("a match");
        let intruders = snapshot.entities.iter().filter(|e| {
            e.owner != Some(play.session.player)
                && matches!(e.entity_type, EntityType::Unit(unit) if unit.is_military())
                && shared::distance(e.position[0], e.position[2], x, z) < HOME
        });
        let facts = play.facts();
        (facts.citizens, facts.soldiers, intruders.count())
    });
    for (citizens, soldiers, intruders) in left {
        // Of six citizens and three hoplites.
        assert!(
            citizens == 6 && soldiers >= 2 && intruders == 0,
            "citizens, soldiers and intruders for a quick player and one who reads: {left:?}"
        );
    }
}

#[test]
fn every_part_takes_a_player_who_reads_the_cards_about_as_long_as_it_says() {
    let mut play = Play::start(0);
    play.reads = true;
    // The basics teach waiting for what the town brings in, and give a
    // player who does as the cards say nothing.
    let done = play.play_until(600, |play| {
        assert_eq!(play.tutorial.given, ResourceBundle::ZERO);
        play.tutorial.phase == Phase::Finished
    });
    assert!(done, "stuck on step {}", play.tutorial.step + 1);
    let mut took = vec![play.seconds()];
    play.tutorial.next_part();
    took.extend(play.play_on());
    for (part, seconds) in PARTS.iter().zip(&took) {
        let minutes = seconds / 60.0;
        assert!(
            (minutes - part.minutes as f32).abs() <= 1.0,
            "{}: {minutes:.1} minutes, not {}",
            part.name,
            part.minutes
        );
    }
    // What the later parts add, with the cards before each.
    let cards: f32 = (0..PARTS.len() - 1).map(cards::reading).sum();
    let added = (took[1..].iter().sum::<f32>() + cards / WORDS_A_SECOND) / 60.0;
    println!("{added:.1} minutes of new material");
    assert!((10.0..=15.0).contains(&added), "{added:.1} minutes");
}

#[test]
fn a_player_can_start_with_any_part_and_finish_from_there() {
    for part in 1..PARTS.len() {
        let mut play = Play::start(part);
        let facts = play.facts();
        // The town the parts before it build, with nothing half done and
        // nothing of its own steps in it.
        assert_eq!(facts.buildings.len(), facts.finished.len(), "{facts:?}");
        for step in &STEPS[..PARTS[part].steps.start] {
            if step.goal != Goal::RivalFalls && step.goal != Goal::SelectCitizens {
                assert!(reached(step.goal, &facts, None), "{}", step.title);
            }
        }
        assert_eq!(facts.soldiers, 3);
        assert!(!reached(STEPS[play.tutorial.step].goal, &facts, None));
        assert!(!facts.won);
        println!("part {} starts at {:.0} s", part + 1, play.seconds());
        // Nobody did the steps before it, and the reports must not say so.
        let progress = play.tutorial.progress().unwrap();
        assert_eq!(progress.done, PARTS[part].steps.start);
        assert_eq!(progress.skipped, progress.done);
        play.play_part();
        let progress = play.tutorial.progress().unwrap();
        assert_eq!(progress.done, PARTS[part].steps.end);
        assert_eq!(progress.skipped, PARTS[part].steps.start);
    }
}

/// Everything two matches could differ in: what a save of each holds, what
/// is on screen and what the next order is numbered.
fn same(a: &mut SimSession, b: &mut SimSession) -> bool {
    let saved = |session: &mut SimSession| {
        let save = session.runtime.as_mut().expect("a match").save();
        ron::to_string(&save.expect("a match to save")).expect("a save")
    };
    saved(a) == saved(b) && a.current == b.current && a.next_sequence == b.next_sequence
}

#[test]
fn a_town_is_the_same_whatever_the_slices_it_is_built_in() {
    for part in 1..PARTS.len() {
        let steps = PARTS[part].steps.start;
        // A look at a time: the shortest slices there can be.
        let mut town = Town::new(&setup(part));
        assert_eq!(town.progress(), (0, steps));
        let mut slices = 1;
        while !town.build(Duration::ZERO) {
            slices += 1;
        }
        assert_eq!(town.progress(), (steps, steps));
        assert!(slices > 100, "{slices} slices");
        let mut sliced = town.into_match();
        assert!(sliced.prepared);
        assert!(same(&mut sliced, &mut begun(part)), "part {}", part + 1);
    }
}

fn tutorial_app() -> App {
    use crate::{presentation, session};
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
        .init_state::<GameState>()
        .add_plugins(TownPlugin)
        .insert_non_send(SimSession::default())
        .insert_non_send(crate::save_load::PendingLoad::default())
        .init_resource::<GameSetupData>()
        .init_resource::<Tutorial>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<session::MatchRoster>()
        .init_resource::<SelectionState>()
        .init_resource::<crate::cities::CityNames>()
        .init_resource::<crate::control_groups::ControlGroups>()
        .init_resource::<crate::camera::CameraHome>()
        .init_resource::<crate::save_load::Autosave>()
        .init_resource::<crate::ui::Pins>()
        .init_resource::<crate::history::MatchRecord>()
        .init_resource::<Settings>()
        .init_resource::<crate::ui::DevConsole>()
        .init_resource::<crate::replay::PendingReplay>()
        .init_resource::<presentation::VisualMap>()
        .init_resource::<presentation::NodeVisuals>()
        .init_resource::<crate::render::ShownBars>()
        .init_resource::<crate::input::BuildingPlacementState>()
        .add_systems(OnEnter(GameState::InGame), session::begin_match)
        .add_systems(OnEnter(GameState::MainMenu), presentation::teardown_match);
    app.update();
    app
}

#[test]
fn a_rescued_town_continues_its_lesson_without_repeating_the_opening() {
    use crate::save_load::{self, PendingLoad, SavedView};
    let mut play = Play::start(0);
    play.play_to(Goal::Placed(BuildingType::Mine));
    let tick = play.session.tick();
    let checkpoint = play.tutorial.checkpoint().unwrap();
    let view = SavedView {
        tutorial: Some(checkpoint),
        selected: play.selected.clone(),
        ..default()
    };
    let (header, mut body) = save_load::save_of(
        "Rescued tutorial",
        &mut play.session,
        &setup(0),
        &crate::session::MatchRoster::default(),
        view,
    )
    .unwrap();
    assert_eq!(header.format, save_load::TUTORIAL_FORMAT);
    let text = save_load::write_text(&header, &body).unwrap();
    let loaded = save_load::load(&text).unwrap();
    let mut app = tutorial_app();
    app.insert_resource(setup(0))
        .insert_non_send(PendingLoad(Some(loaded)));
    app.world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::InGame);
    app.update();
    let session = app.world().non_send::<SimSession>();
    assert!(session.loaded);
    assert_eq!(session.tick(), tick);
    let resumed = app.world().resource::<Tutorial>();
    assert_eq!(resumed.checkpoint(), Some(checkpoint));
    let progress = resumed.progress().unwrap();
    assert_eq!(progress.skipped, progress.done);
    assert!(progress.done > 0);
    assert_eq!(resumed.goal(), Some(Goal::Placed(BuildingType::Mine)));
    assert!(!resumed.holds());
    assert!(resumed.seen.is_some());
    body.view.tutorial.as_mut().unwrap().step = STEPS.len();
    let invalid = save_load::write_text(&header, &body).unwrap();
    assert!(matches!(
        save_load::load(&invalid),
        Err(save_load::LoadError::Damaged)
    ));
}

/// From the menu's Start to the match, and back to the menu halfway.
#[test]
fn a_town_left_half_built_is_in_no_later_match() {
    let mut app = tutorial_app();
    let go = |app: &mut App, to: GameState| {
        let mut next = app.world_mut().resource_mut::<NextState<GameState>>();
        next.set(to);
        app.update();
    };
    // As the main menu does it, which a test there checks.
    let start = |app: &mut App, part: usize, to: GameState| {
        app.insert_resource(setup(part));
        go(app, to);
    };
    let state = |app: &App| app.world().resource::<State<GameState>>().get().clone();
    // Whether the town's match is set up, and the steps behind it.
    let town = |app: &App| {
        let town = app.world().non_send::<PendingTown>().0.as_ref();
        town.map(|town| (town.session.started, town.progress().0))
    };
    // What the rest of the game sees.
    let shown = |app: &App| {
        let session = app.world().non_send::<SimSession>();
        (session.started, session.prepared, session.tick())
    };

    let part = PARTS.len() - 1;
    let steps = PARTS[part].steps.start;
    start(&mut app, part, GameState::Preparing);
    // The first frame only puts the loading note up.
    assert_eq!(town(&app), Some((false, 0)));
    while town(&app).is_some_and(|(_, done)| done < 3) {
        app.update();
    }
    let (begun_already, done) = town(&app).expect("a town being built");
    assert!(begun_already && done < steps, "{done} steps in one slice");
    assert_eq!(state(&app), GameState::Preparing);
    assert_eq!(shown(&app), (false, false, 0));

    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.press(KeyCode::Escape);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    app.update();
    assert_eq!(state(&app), GameState::MainMenu);
    assert_eq!(town(&app), None);
    assert_eq!(shown(&app), (false, false, 0));

    // The basics begin with nothing built.
    start(&mut app, 0, GameState::InGame);
    assert_eq!(shown(&app), (true, false, 0));
    let mut bars = app.world_mut().resource_mut::<crate::render::ShownBars>();
    bars.show(Vec2::ZERO, 28.0, 1.0);
    go(&mut app, GameState::MainMenu);
    let mut bars = app.world_mut().resource_mut::<crate::render::ShownBars>();
    assert!(bars.seen().is_empty(), "a health bar left in the menu");

    // And the same part again with the whole town, built from the start.
    start(&mut app, part, GameState::Preparing);
    assert_eq!(town(&app), Some((false, 0)));
    while state(&app) == GameState::Preparing {
        app.update();
    }
    assert_eq!(state(&app), GameState::InGame);
    assert_eq!(town(&app), None);
    let mut session = app.world_mut().non_send_mut::<SimSession>();
    assert!(session.started && session.prepared);
    assert!(same(&mut session, &mut begun(part)));
}

/// Before every step they spend all they have on something else.
#[test]
fn a_player_who_wastes_everything_still_gets_through() {
    for part in 0..PARTS.len() {
        let mut play = Play::start(part);
        while play.tutorial.phase == Phase::Goals {
            play.squander();
            play.play_step(400);
        }
    }
}

#[test]
fn a_player_with_no_citizens_left_is_given_one_and_told() {
    let mut play = Play::start(1);
    play.squander();
    play.lose_every_citizen();
    play.wait(2);
    assert_eq!(play.facts().citizens, 0);
    assert_eq!(play.tutorial.trouble, Some(Snag::NoCitizens));
    let focus = play.tutorial.focus().unwrap();
    assert!(focus.trains(UnitType::Citizen) && focus.building().is_none());
    play.play_step(120);
    assert!(play.facts().has(BuildingType::Library));
}

/// The basics too help a player with nothing coming in, only later.
#[test]
fn the_basics_wait_before_they_help_a_player_with_nothing_left() {
    let mut play = Play::start(0);
    play.play_to(Goal::Placed(BuildingType::LumberCamp));
    // Every citizen gone and nothing left to train another with.
    play.squander();
    play.lose_every_citizen();
    play.wait(10);
    assert_eq!(play.tutorial.trouble, Some(Snag::NoCitizens));
    assert_eq!(play.tutorial.given, ResourceBundle::ZERO);
    play.wait(BROKE as u32);
    assert!(play.tutorial.given.food > 0);
    play.play_step(120);
    assert!(play.facts().citizens > 0);
}

#[test]
fn a_full_population_is_explained_and_can_be_thinned_out() {
    let mut play = Play::start(2);
    play.play_to(Goal::Army(ARMY));
    while play.facts().room > 0 {
        play.grant(500);
        play.queue(BuildingType::TownCenter, UnitType::Citizen);
        play.wait(1);
    }
    play.wait(3);
    assert_eq!(play.tutorial.trouble, Some(Snag::FullHouse));
    let mut entities = town::citizens(&play.session);
    entities.truncate(20);
    play.session.enqueue(GameCommand::Delete { entities });
    play.wait(1);
    assert_eq!(play.tutorial.trouble, None);
    play.play_step(120);
}

#[test]
fn with_no_room_for_a_second_city_the_steps_that_need_one_are_passed_over() {
    let mut play = Play::start(1);
    play.play_to(Goal::Cities(2));
    // Barracks over every last place a city could go.
    play.grant(20_000);
    play.wait(1);
    while let Some((x, z)) = town::ground_near(&play.session, BuildingType::TownCenter, (0., 0.)) {
        play.session.enqueue(GameCommand::Build {
            builders: Vec::new(),
            building_type: BuildingType::Barracks,
            grid_x: shared::tile_grid_step(x),
            grid_z: shared::tile_grid_step(z),
        });
        town::run(&mut play.session, 1);
    }
    play.play_part();
    let facts = play.facts();
    assert_eq!((facts.cities(), facts.trade_roads), (1, 0));
    assert_eq!(play.tutorial.phase, Phase::Finished);
}

#[test]
fn a_route_too_short_to_pay_is_still_a_route() {
    let mut play = Play::start(1);
    play.play_to(Goal::Cities(2));
    let (x, z) = town::capital(&play.session).unwrap();
    let beside = town::ground_near(&play.session, BuildingType::TownCenter, (0., 0.)).unwrap();
    let tiles = shared::route_tiles((x, z), (beside.0 as f32, beside.1 as f32));
    assert_eq!(shared::gold_per_trip(tiles), 0, "{tiles} tiles");
    let builders = town::citizens(&play.session);
    play.session.enqueue(GameCommand::Build {
        builders,
        building_type: BuildingType::TownCenter,
        grid_x: shared::tile_grid_step(beside.0),
        grid_z: shared::tile_grid_step(beside.1),
    });
    play.wait(1);
    play.play_part();
    assert_eq!(play.facts().trade_roads, 1);
}

#[test]
fn a_player_who_wins_early_goes_on_learning_and_skips_the_war() {
    let mut play = Play::start(1);
    // An army fit for the capital, before the second part is over.
    play.grant(3_000);
    play.wait(1);
    for _ in 0..10 {
        play.queue(BuildingType::Barracks, UnitType::Infantry);
    }
    play.wait(25);
    for _ in 0..5 {
        play.queue(BuildingType::Barracks, UnitType::Infantry);
    }
    play.wait(15);
    let (entities, target) = (play.army(), play.rivals_capital());
    play.session
        .enqueue(GameCommand::Attack { entities, target });
    play.wait(200);
    assert!(play.facts().won);
    // The lesson isn't over, so the match's own end must wait.
    assert_eq!(play.goal(), Goal::Placed(BuildingType::Library));
    assert!(play.tutorial.teaching());
    play.play_part();
    // And then there is nobody left to go to war with.
    assert_eq!(play.tutorial.phase, Phase::Over);
    assert_eq!(play.tutorial.finished, [1, 2]);
    assert_eq!(play.tutorial.progress().unwrap().done, STEPS.len());
}

#[test]
fn an_army_lost_on_the_way_is_raised_again() {
    // The three of the basics, before they have brought anything down (in a
    // town of the next part's, which is what the basics leave).
    let mut play = Play::start(1);
    (play.tutorial.part, play.tutorial.began, play.tutorial.step) = (0, 0, 7);
    assert_eq!(play.goal(), Goal::RivalFalls);
    let entities = play.army();
    play.session.enqueue(GameCommand::Delete { entities });
    play.wait(2);
    assert_eq!(play.tutorial.trouble, Some(Snag::NoSoldiers));
    assert!(play.tutorial.focus().unwrap().trains(UnitType::Archer));
    play.play_step(400);

    // And most of those sent against the capital.
    let mut play = Play::start(2);
    play.play_to(Goal::CapitalTaken);
    let mut entities = play.army();
    entities.truncate(13);
    play.session.enqueue(GameCommand::Delete { entities });
    play.wait(2);
    assert_eq!(play.tutorial.trouble, Some(Snag::LostArmy));
    assert!(play.tutorial.given.food > 0);
    play.play_part();
    assert!(play.facts().won);
}

#[test]
fn a_building_nobody_builds_and_a_caravan_that_stopped_are_pointed_out() {
    let mut play = Play::start(1);
    play.play_to(Goal::Research);
    let (entities, building) = (
        town::citizens(&play.session),
        play.building(BuildingType::LumberCamp),
    );
    play.session
        .enqueue(GameCommand::Work { entities, building });
    play.wait(2);
    assert_eq!(
        play.tutorial.trouble,
        Some(Snag::Unattended(BuildingType::Library))
    );
    let (entities, building) = (
        town::citizens(&play.session),
        play.building(BuildingType::Library),
    );
    play.session
        .enqueue(GameCommand::Work { entities, building });
    play.wait(2);
    assert_eq!(play.tutorial.trouble, None);

    play.play_to(Goal::TradeRoad);
    assert!(play.play_until(120, |play| play.facts().trading));
    let entities = play.mine(|kind| kind == EntityType::Unit(UnitType::Caravan));
    play.session.enqueue(GameCommand::Stop {
        entities: entities.clone(),
    });
    play.wait(2);
    assert_eq!(play.tutorial.trouble, Some(Snag::IdleCaravan));
    let to = play.mine(|kind| kind == EntityType::Building(BuildingType::TownCenter))[1];
    play.session.enqueue(GameCommand::Trade {
        caravans: entities,
        to,
    });
    play.play_step(60);
}

/// The tutorial's own map: wood and stone beside the town, ground for a
/// second city far enough off for its trade to pay, and the rival's town a
/// walk away in the direction the attack step names.
#[test]
fn the_tutorial_map_has_what_its_steps_ask_for() {
    let play = Play::start(1);
    let mine = town::capital(&play.session).unwrap();
    let info = play.session.info.as_ref().unwrap();
    let near = |resource: ResourceType| {
        info.nodes().iter().any(|node| {
            node.resource == resource
                && (node.position[0] - mine.0).hypot(node.position[2] - mine.1) < 10.0
        })
    };
    assert!(near(ResourceType::Wood), "no forest by the town");
    assert!(near(ResourceType::Stone), "no mountain by the town");
    let rival = play.facts().rival_capital.unwrap().at;
    let apart = (rival.0 - mine.0).hypot(rival.1 - mine.1);
    // A little over a minute's march.
    assert!(apart < 220.0, "the rival is {apart} tiles away");
    assert_eq!(play.tutorial.rival, screen_direction(mine, rival));
    let (x, z) = town::city_site(&play.session).expect("room for a second city");
    let tiles = shared::route_tiles(mine, (x as f32, z as f32));
    assert!(shared::gold_per_trip(tiles) > 0, "{tiles} tiles");
    // And a rare resource the second age knows on the town's own land.
    let rare = town::nearest_rare(&play.session).expect("a rare resource");
    let owner = info.territory().owner_at(rare.at().0, rare.at().1);
    assert_eq!(owner, Some(play.session.player));
    // The town a later part starts from works its wood and stone.
    let snapshot = play.session.current.as_ref().unwrap();
    for building in [BuildingType::LumberCamp, BuildingType::Mine] {
        let id = play.building(building);
        let place = snapshot.entities.iter().find(|e| e.id == id).unwrap();
        let slots = place.workplace.as_ref().unwrap().slots;
        assert!(slots >= 4, "{building:?} has {slots}");
    }
}

#[test]
fn every_step_is_short_and_says_where_to_go() {
    for step in STEPS {
        assert!(step.title.len() <= 24, "{}", step.title);
        let length = step.instruction.concat().len() + step.text.len();
        assert!(length <= 260, "{}: {length}", step.title);
        assert!(!step.text.contains("  "), "{}", step.title);
        assert!(!step.instruction[1].is_empty());
        let shown = (step.instruction.concat() + step.text)
            .replace("{rival}", "north")
            .replace("{site}", "north");
        let shown = crate::keys::Keys::default().fill(&shown).into_owned();
        assert!(!shown.contains('{'), "{shown}");
    }
    for goal in [Goal::RivalFalls, Goal::March(MARCHED)] {
        let step = STEPS.iter().find(|step| step.goal == goal).unwrap();
        assert!(step.text.contains("{rival}"), "{}", step.title);
    }
    for goal in [Goal::Cities(2), Goal::Rare] {
        let step = STEPS.iter().find(|step| step.goal == goal).unwrap();
        assert!(step.text.contains("{site}"), "{}", step.title);
    }
    // It starts from three citizens: training must ask for more.
    assert!(STEPS
        .iter()
        .any(|step| matches!(step.goal, Goal::Citizens(n) if n > 3)));
    // What stands in for the second paragraph is no longer than it.
    for snag in [
        Snag::NoCitizens,
        Snag::FullHouse,
        Snag::Unattended(BuildingType::University),
        Snag::NeedsTrack("science"),
        Snag::AwaitsTrack("science"),
        Snag::FewTracks,
        Snag::IdleCaravan,
        Snag::NoSoldiers,
        Snag::LostArmy,
        Snag::LostCity,
    ] {
        assert!(snag.text().len() <= 130, "{}", snag.text());
        assert!(!snag.text().contains("  "), "{}", snag.text());
    }
}

/// The dashboard names steps by number, so its list must be this one.
#[test]
fn the_servers_dashboard_knows_the_steps_by_the_same_numbers() {
    let source = include_str!("../../../../server/src/stats_api.rs");
    let list = source
        .split_once("const TUTORIAL_STEPS")
        .and_then(|(_, rest)| rest.split_once("= ["))
        .and_then(|(_, rest)| rest.split_once("];"))
        .map(|(list, _)| list)
        .expect("the dashboard's list");
    let names: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
    let titles: Vec<&str> = STEPS.iter().map(|step| step.title).collect();
    assert_eq!(names, titles);
    // Reports already kept count these eight.
    assert_eq!(
        titles[..8],
        [
            "Select your citizens",
            "Build a farm",
            "Cut wood",
            "Quarry stone",
            "Train citizens",
            "Build a barracks",
            "Raise an army",
            "Attack"
        ]
    );
}

#[test]
fn the_parts_follow_one_another_through_every_step() {
    let mut next = 0;
    for part in &PARTS {
        assert_eq!(part.steps.start, next, "{}", part.name);
        next = part.steps.end;
    }
    assert_eq!(next, STEPS.len());
}

/// The cards name these in prose, so the data must still agree.
#[test]
fn research_opens_what_the_cards_say_it_does() {
    let data = sim::GameData::embedded();
    let tree = &data.tech_tree;
    let first = tree.first_age().id.clone();
    let level = |line: &str| {
        tree.library_tracks_in(&first)
            .find(|tech| tech.line.as_deref() == Some(line))
            .unwrap_or_else(|| panic!("no {line} in the first age"))
    };
    for line in TRACKS {
        level(line);
    }
    assert!(level("civic")
        .effects
        .iter()
        .any(|effect| matches!(effect, shared::Effect::CityLimitBonus { amount } if *amount > 0)));
    let unlocked = |building| {
        let def = data.building_defs.for_type(building).unwrap();
        def.unlocked_by.clone()
    };
    assert_eq!(
        unlocked(BuildingType::Stable),
        Some(level("military").id.clone())
    );
    assert_eq!(
        unlocked(BuildingType::University),
        Some(level("science").id.clone())
    );
    assert_eq!(
        tree.next_age(&first).unwrap().needs_research,
        TRACKS.len() as u32
    );
    // "From the third age on, every advance costs knowledge."
    for age in &tree.ages {
        assert_eq!(age.cost.knowledge > 0, age.order >= 3, "{}", age.name);
    }
    assert_eq!(tree.ages.len(), 8);
    let second = &tree.next_age(&first).unwrap().id;
    for building in [BuildingType::Market, BuildingType::Temple] {
        let def = data.building_defs.for_type(building).unwrap();
        assert_eq!(def.required_age.as_ref(), Some(second), "{building:?}");
    }
    let university = data
        .building_defs
        .for_type(BuildingType::University)
        .unwrap();
    let work = university.work.unwrap();
    assert_eq!((work.slots, work.per_minute), (6, 12));
    assert_eq!(shared::LOT, 100);
    assert_eq!(sim::ASSIMILATION_SECONDS, 60);
    // No more than the queue of the barracks holds, with three there already.
    let foot: u32 = ARMY
        .iter()
        .filter(|(unit, _)| *unit != UnitType::Cavalry)
        .map(|(_, count)| count)
        .sum();
    assert!(foot as usize <= shared::PRODUCTION_QUEUE_SIZE + 3);
}

/// What the cards say each soldier is for: extra damage, reach and speed,
/// never who wins a fight.
#[test]
fn each_soldier_is_good_at_what_the_cards_say() {
    use UnitType::*;
    let data = sim::GameData::embedded();
    let def = |unit| data.unit_defs.for_type(unit).unwrap();
    let extra = |unit, against| def(unit).bonus_vs.get(&against).is_some_and(|b| *b > 100);
    let to_buildings = |unit| def(unit).damage_to_building(0, 0);
    assert!(extra(Infantry, Cavalry));
    for other in [Archer, Cavalry, MountedArcher] {
        assert!(to_buildings(Infantry) > to_buildings(other), "{other:?}");
    }
    for engine in [Catapult, Trebuchet] {
        assert!(to_buildings(engine) > to_buildings(Infantry), "{engine:?}");
        assert!(extra(Cavalry, engine), "{engine:?}");
    }
    assert!(extra(Cavalry, Archer) && extra(Cavalry, Citizen));
    for other in [Infantry, Cavalry] {
        assert!(def(Archer).attack_range > def(other).attack_range + 1.0);
    }
    for other in [Infantry, Archer, Catapult, Trebuchet] {
        assert!(def(Cavalry).speed > def(other).speed, "{other:?}");
    }
}

#[test]
fn goals_are_met_by_what_the_player_has_done() {
    let mut now = facts();
    assert!(!reached(Goal::SelectCitizens, &now, None));
    now.citizens_selected = true;
    assert!(reached(Goal::SelectCitizens, &now, None));

    assert!(!reached(Goal::Placed(BuildingType::Farm), &now, None));
    now.buildings.push(BuildingType::Farm);
    assert!(reached(Goal::Placed(BuildingType::Farm), &now, None));
    assert!(!reached(Goal::Placed(BuildingType::Mine), &now, None));

    assert!(!reached(Goal::Citizens(7), &now, None));
    now.citizens = 7;
    assert!(reached(Goal::Citizens(7), &now, None));
    now.soldiers = 2;
    assert!(!reached(Goal::Soldiers(3), &now, None));
    now.soldiers = 3;
    assert!(reached(Goal::Soldiers(3), &now, None));

    // Ordered is enough for the research, and only being there for the age.
    assert!(!reached(Goal::Research, &now, None));
    for track in &mut now.tracks {
        track.ordered = track.line != "commerce";
    }
    assert!(reached(Goal::Research, &now, None));
    assert!(!reached(Goal::Age(2), &now, None));
    now.age = 2;
    assert!(reached(Goal::Age(2), &now, None));

    assert!(!reached(Goal::Cities(2), &now, None));
    now.buildings.push(BuildingType::TownCenter);
    assert!(reached(Goal::Cities(2), &now, None));
    assert!(!reached(Goal::TradeRoad, &now, None));
    now.trade_roads = 1;
    assert!(reached(Goal::TradeRoad, &now, None));

    now.units = ARMY.iter().copied().collect();
    assert!(reached(Goal::Army(ARMY), &now, None));
    now.units.insert(UnitType::Cavalry, 1);
    assert!(!reached(Goal::Army(ARMY), &now, None));
}

#[test]
fn a_rival_falls_only_when_one_is_gone_not_taken() {
    let ids = |ids: &[u64]| ids.iter().map(|&id| EntityId::new(id)).collect();
    let before = Facts {
        rivals: ids(&[5, 6]),
        present: ids(&[1, 5, 6]),
        ..facts()
    };
    // Nothing seen before: nothing could have fallen.
    assert!(!reached(Goal::RivalFalls, &before, None));
    // Both still there.
    assert!(!reached(Goal::RivalFalls, &before, Some(&before)));
    // 6 changed hands: still in the snapshot.
    let taken = Facts {
        rivals: ids(&[5]),
        present: ids(&[1, 5, 6]),
        ..facts()
    };
    assert!(!reached(Goal::RivalFalls, &taken, Some(&before)));
    // 6 is gone.
    let fell = Facts {
        rivals: ids(&[5]),
        present: ids(&[1, 5]),
        ..facts()
    };
    assert!(reached(Goal::RivalFalls, &fell, Some(&before)));
    // Nobody is left to bring down, however that came about.
    let alone = Facts {
        rivals: ids(&[]),
        present: ids(&[1]),
        ..facts()
    };
    assert!(reached(Goal::RivalFalls, &alone, None));
}

#[test]
fn a_city_taken_must_be_held_until_the_match_is_won() {
    let mut now = facts();
    for goal in [Goal::March(MARCHED), Goal::CapitalTaken, Goal::Victory] {
        assert!(!reached(goal, &now, None));
    }
    let city = now.rival_capital.as_mut().unwrap();
    (city.mine, city.settles_in) = (true, Some(40));
    assert!(reached(Goal::March(MARCHED), &now, None));
    assert!(reached(Goal::CapitalTaken, &now, None));
    assert!(!reached(Goal::Victory, &now, None));
    assert_eq!(help::snag(Goal::Victory, &now), None);
    // Taken back before it settled.
    now.rival_capital.as_mut().unwrap().mine = false;
    assert_eq!(help::snag(Goal::Victory, &now), Some(Snag::LostCity));
    now.won = true;
    assert!(reached(Goal::Victory, &now, None));
}

#[test]
fn steps_already_done_are_passed_over_and_the_last_of_a_part_ends_it() {
    let mut tutorial = Tutorial {
        phase: Phase::Goals,
        ..Tutorial::default()
    };
    let mut now = facts();
    now.citizens_selected = true;
    now.buildings = vec![BuildingType::Farm, BuildingType::Mine];
    tutorial.advance(&now, None);
    // Selected and a farm: on to the lumber camp, though the mine is up.
    assert_eq!(
        tutorial.goal(),
        Some(Goal::Placed(BuildingType::LumberCamp))
    );
    tutorial.seen = Some((1, now.clone()));
    assert_eq!(
        tutorial.focus().and_then(|focus| focus.building()),
        Some(BuildingType::LumberCamp)
    );
    assert!(!tutorial.holds());

    now.buildings
        .extend([BuildingType::LumberCamp, BuildingType::Barracks]);
    now.citizens = 6;
    now.soldiers = 3;
    now.rivals.insert(EntityId::new(10));
    now.present = now.rivals.clone();
    tutorial.advance(&now, None);
    assert_eq!(tutorial.goal(), Some(Goal::RivalFalls));
    let mut after = now.clone();
    after.present.remove(&EntityId::new(10));
    tutorial.advance(&after, Some(&now));
    assert_eq!(tutorial.phase, Phase::Finished);
    assert_eq!(tutorial.finished, [0]);
    assert!(tutorial.holds() && tutorial.teaching());
    assert_eq!(tutorial.focus(), None);

    // A library laid before the part began is passed over in it.
    tutorial.next_part();
    assert!(!tutorial.holds());
    after.buildings.push(BuildingType::Library);
    tutorial.advance(&after, None);
    assert_eq!(tutorial.goal(), Some(Goal::Research));
}

/// The system that runs it in a match: a card holds the match, the steps hold
/// its end back, gifts reach the player and a finished part is remembered.
#[test]
fn the_cards_hold_the_match_and_a_finished_part_is_remembered() {
    use crate::ui::{BattleNews, Tips};
    let part = 1;
    let mut app = App::new();
    app.insert_resource(setup(part))
        .insert_non_send(begun(part))
        .init_resource::<SelectionState>()
        .init_resource::<Tutorial>()
        .init_resource::<Tips>()
        .init_resource::<BattleNews>()
        .init_resource::<Settings>()
        .add_systems(Update, track_tutorial);
    let holds = |app: &App| app.world().resource::<Tips>().holds();
    app.update();
    assert!(holds(&app), "the opening card is up");

    // On its first step: the market of a later one, bought with what the
    // tutorial gives.
    let step = STEPS
        .iter()
        .position(|step| step.goal == Goal::Placed(BuildingType::Market))
        .unwrap();
    let mut tutorial = app.world_mut().resource_mut::<Tutorial>();
    (tutorial.phase, tutorial.step) = (Phase::Goals, step);
    app.update();
    assert!(!holds(&app));
    let given = app.world().resource::<Tutorial>().given;
    assert!(given != ResourceBundle::ZERO);
    let stock = |app: &App| {
        let session = app.world().non_send::<SimSession>();
        Facts::of(session, &[]).unwrap().stock
    };
    let before = stock(&app);
    town::run(&mut app.world_mut().non_send_mut::<SimSession>(), 1);
    assert!(stock(&app).total() >= (before + given).total());
    assert!(app.world().resource::<Settings>().tutorial_done.is_empty());

    // Past the last step of the part.
    app.world_mut().resource_mut::<Tutorial>().step = PARTS[part].steps.end;
    app.update();
    assert!(holds(&app), "the card between two parts is up");
    let done = &app.world().resource::<Settings>().tutorial_done;
    assert_eq!(done, &[PARTS[part].key]);
}

#[test]
fn a_skipped_tutorial_leaves_the_match_alone() {
    let mut play = Play::start(1);
    play.tutorial.phase = Phase::Over;
    assert!(play.tutorial.running() && !play.tutorial.holds());
    assert!(!play.tutorial.teaching());
    assert_eq!(play.tutorial.focus(), None);
}

#[test]
fn the_tile_outlined_is_the_next_one_needed() {
    let mut now = facts();
    let wanted = |goal, now: &Facts| help::focus(goal, now);
    let research = |ids: &[&str]| {
        let ids = ids.iter().map(|id| (*id).to_owned()).collect();
        Some(Focus::Research(ids))
    };
    assert_eq!(
        wanted(Goal::Research, &now),
        research(&["military_1", "civic_1", "science_1"])
    );
    now.tracks[0].ordered = true;
    now.tracks[3].done = true;
    assert_eq!(wanted(Goal::Research, &now), research(&["civic_1"]));
    // Another track instead of one later steps count on won't do, and an age
    // that asks for more than those has any of the rest outlined too.
    now.tracks[2].done = true;
    assert_eq!(wanted(Goal::Research, &now), research(&["civic_1"]));
    now.tracks[2].done = false;
    now.tracks_needed = 4;
    let both = research(&["civic_1", "commerce_1"]);
    assert_eq!(wanted(Goal::Research, &now), both);
    now.tracks_needed = 3;
    // The age waits for the research, and is outlined until it is ordered.
    assert_eq!(wanted(Goal::Age(2), &now), research(&["civic_1"]));
    now.tracks[1].ordered = true;
    assert_eq!(wanted(Goal::Age(2), &now), None);
    for track in &mut now.tracks[..2] {
        (track.done, track.ordered) = (true, false);
    }
    assert_eq!(wanted(Goal::Age(2), &now), research(&["second"]));
    now.advancing = Some(0.5);
    assert_eq!(wanted(Goal::Age(2), &now), None);

    // First someone to send, then the order.
    assert_eq!(
        wanted(Goal::Exploring, &now),
        Some(Focus::Train(vec![UnitType::Scout]))
    );
    now.training.insert(UnitType::Scout, 1);
    assert_eq!(wanted(Goal::Exploring, &now), Some(Focus::Explore));

    // Only the soldiers still missing.
    now.units.insert(UnitType::Archer, 4);
    now.training.insert(UnitType::Infantry, 3);
    let army = wanted(Goal::Army(ARMY), &now).unwrap();
    assert!(army.trains(UnitType::Infantry) && army.trains(UnitType::Cavalry));
    assert!(!army.trains(UnitType::Archer));

    assert!(Focus::TrainSoldiers.trains(UnitType::Archer));
    assert!(!Focus::TrainSoldiers.trains(UnitType::Citizen));
    assert_eq!(Focus::TrainSoldiers.building(), None);
}

#[test]
fn research_the_tutorial_outlines_is_always_on_a_tile_of_the_library() {
    // The cards say to select the library and click it: never that it might
    // be hidden in the tree.
    let steps = [
        Goal::Research,
        Goal::Age(2),
        Goal::Cities(2),
        Goal::Placed(BuildingType::University),
        Goal::Placed(BuildingType::Stable),
    ];
    let outlined = std::cell::RefCell::new(BTreeSet::new());
    let mut play = Play::start(1);
    let advanced = play.play_until(600, |play| {
        // Whichever of them the player is on, however far the research is.
        let facts = play.facts();
        let tiles = command_card::next_steps(&play.session, BuildingType::Library);
        // The tutorial is past a goal as soon as it is reached.
        for goal in steps
            .into_iter()
            .filter(|goal| !reached(*goal, &facts, None))
        {
            let Some(Focus::Research(ids)) = help::focus(goal, &facts) else {
                continue;
            };
            for id in ids {
                assert!(tiles.contains(&id), "{goal:?} outlines {id}, not on a tile");
                outlined.borrow_mut().insert(id);
            }
        }
        facts.age >= 2
    });
    assert!(advanced);
    let outlined: Vec<String> = outlined.into_inner().into_iter().collect();
    let second = play.facts().second_age;
    let mut all = ["civic_1", "military_1", "science_1", &second];
    all.sort();
    assert_eq!(outlined, all);
}

#[test]
fn a_step_says_what_is_in_its_way() {
    let snag = help::snag;
    let mut now = facts();
    let stable = Goal::Placed(BuildingType::Stable);
    assert_eq!(snag(stable, &now), Some(Snag::NeedsTrack("military")));
    now.tracks[0].ordered = true;
    assert_eq!(snag(stable, &now), Some(Snag::AwaitsTrack("military")));
    now.tracks[0].done = true;
    assert_eq!(snag(stable, &now), None);
    // The second city waits for Civic only while it is one too many.
    assert_eq!(snag(Goal::Cities(2), &now), Some(Snag::NeedsTrack("civic")));
    now.city_limit = 2;
    assert_eq!(snag(Goal::Cities(2), &now), None);
    assert_eq!(snag(Goal::Age(2), &now), Some(Snag::FewTracks));

    // At the cap nothing can be trained, but what is in training still comes.
    now.room = 0;
    assert_eq!(snag(Goal::Citizens(10), &now), Some(Snag::FullHouse));
    now.training.insert(UnitType::Citizen, 4);
    assert_eq!(snag(Goal::Citizens(10), &now), None);
    (now.citizens, now.training) = (0, Default::default());
    now.units.clear();
    assert_eq!(snag(stable, &now), Some(Snag::FullHouse));
    now.room = 1;
    assert_eq!(snag(stable, &now), Some(Snag::NoCitizens));
}

#[test]
fn a_step_is_out_of_reach_only_when_what_it_needs_has_nowhere_to_go() {
    let out = |goal, now: &Facts, open: &[BuildingType]| {
        help::out_of_reach(goal, now, |building| open.contains(&building))
    };
    let mut now = facts();
    let library = Goal::Placed(BuildingType::Library);
    assert!(!out(library, &now, &[BuildingType::Library]));
    // No library: no research, no age, and no market, which waits for one.
    for goal in [
        library,
        Goal::Research,
        Goal::Age(2),
        Goal::Placed(BuildingType::Market),
    ] {
        assert!(out(goal, &now, &[BuildingType::Market]), "{goal:?}");
    }
    now.buildings.push(BuildingType::Library);
    assert!(!out(Goal::Age(2), &now, &[]));
    // The city the match began with is no second one.
    assert!(out(Goal::Cities(2), &now, &[]));
    now.buildings.push(BuildingType::Market);
    assert!(out(Goal::TradeRoad, &now, &[]));
    now.buildings.push(BuildingType::TownCenter);
    assert!(!out(Goal::TradeRoad, &now, &[]));
    assert!(!out(Goal::CapitalTaken, &now, &[]));
}

#[test]
fn a_gift_is_what_is_missing_and_never_fills_the_stores() {
    let mut now = facts();
    now.stock = ResourceBundle::new(100, 480, 0);
    let price = ResourceBundle::new(150, 600, 80);
    assert_eq!(
        help::shortfall(&price, &now),
        ResourceBundle::new(50, 20, 80)
    );
    now.stock = ResourceBundle::new(150, 700, 80);
    assert_eq!(help::shortfall(&price, &now), ResourceBundle::ZERO);
}

#[test]
fn the_rival_is_told_as_a_way_across_the_screen() {
    // Screen east is grid (+x, -z), north (+x, +z).
    assert_eq!(screen_direction((0.0, 0.0), (10.0, -10.0)), "east");
    assert_eq!(screen_direction((0.0, 0.0), (10.0, 10.0)), "north");
    assert_eq!(screen_direction((0.0, 0.0), (-10.0, 10.0)), "west");
    assert_eq!(screen_direction((0.0, 0.0), (-10.0, -10.0)), "south");
    assert_eq!(screen_direction((0.0, 0.0), (10.0, 0.0)), "north-east");
    assert_eq!(screen_direction((5.0, 5.0), (5.0, -5.0)), "south-east");
}
