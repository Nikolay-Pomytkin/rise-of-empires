//! The tutorial: a match of its own (`GameSetupData::start_tutorial`: open
//! land, a fixed seed, one peaceful rival) that walks a new player through
//! building a town and winning a first fight, one goal at a time.
//!
//! Presentation only. Each goal is checked off from the snapshots and the
//! selection ([`Facts`], [`reached`]), never from the sim, and the steps
//! only say what to do: the player does it with the game's own controls. A
//! painted card opens the match and another closes the tutorial; while either is
//! up a match the client runs waits, as for the tips (`Tips::holds`). In
//! between, the goal sits in the top right corner, and the command card
//! outlines the tile it needs ([`Tutorial::focus`]).

mod cards;

use std::collections::BTreeSet;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use cards::{Choice, Page};
use shared::{BuildingType, EntityId, EntityType, PlayerId, UnitType, WorldSnapshot};

use super::{main_menu::Scene, BuildIcons, PauseMenuState, UnitIcons};
use crate::game_state::{GameSetupData, GameState};
use crate::input::SelectionState;
use crate::session::SimSession;
use crate::settings::Settings;

/// What a step asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// At least one of the player's citizens selected.
    SelectCitizens,
    /// A building of the type laid down (begun is enough).
    Placed(BuildingType),
    /// This many of the player's citizens.
    Citizens(u32),
    /// This many of the player's soldiers.
    Soldiers(u32),
    /// One of the rival's units or buildings brought down.
    RivalFalls,
}

/// The command card tile a step needs, outlined there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// A building in the grid or catalog, or its tab when another is open.
    Building(BuildingType),
    /// A unit on a training card.
    Train(UnitType),
    /// Every soldier on a training card.
    TrainSoldiers,
}

impl Focus {
    /// The building tile it outlines, if any.
    pub fn building(self) -> Option<BuildingType> {
        match self {
            Focus::Building(building) => Some(building),
            _ => None,
        }
    }

    /// Whether it outlines the training tile of `unit`.
    pub fn trains(self, unit: UnitType) -> bool {
        match self {
            Focus::Train(wanted) => unit == wanted,
            Focus::TrainSoldiers => unit.is_military(),
            Focus::Building(_) => false,
        }
    }
}

/// One step of the tutorial.
pub struct Step {
    pub title: &'static str,
    /// The middle span highlights the action or target.
    pub instruction: [&'static str; 3],
    /// Why it matters or where to look. `{rival}` is replaced by the way to the rival's
    /// town, as a direction on the screen.
    pub text: &'static str,
    pub goal: Goal,
    pub focus: Option<Focus>,
}

/// The steps, in order.
pub const STEPS: &[Step] = &[
    Step {
        title: "Select your citizens",
        instruction: ["Hold the left mouse button and ", "drag a box", " around your citizens."],
        text: "Find them beside your Small City, dressed in your team color.",
        goal: Goal::SelectCitizens,
        focus: None,
    },
    Step {
        title: "Build a farm",
        instruction: ["Choose ", "Farm under Civilian", " and click open ground near your Small City."],
        text: "Citizens build the farm, then work it for food. Open the catalog to see names and prices.",
        goal: Goal::Placed(BuildingType::Farm),
        focus: Some(Focus::Building(BuildingType::Farm)),
    },
    Step {
        title: "Cut wood",
        instruction: ["Select a citizen and build a ", "lumber camp", " beside a forest."],
        text: "The more trees along its edge, the more woodcutters can work there.",
        goal: Goal::Placed(BuildingType::LumberCamp),
        focus: Some(Focus::Building(BuildingType::LumberCamp)),
    },
    Step {
        title: "Quarry stone",
        instruction: ["Build a ", "mine", " against the foot of a mountain."],
        text: "Your citizens quarry stone from the peaks that touch the mine.",
        goal: Goal::Placed(BuildingType::Mine),
        focus: Some(Focus::Building(BuildingType::Mine)),
    },
    Step {
        title: "Train citizens",
        instruction: ["Select your Small City and train citizens until you have ", "six in total", "."],
        text: "New citizens find work on their own. To assign one, select them and right-click a workplace.",
        goal: Goal::Citizens(6),
        focus: Some(Focus::Train(UnitType::Citizen)),
    },
    Step {
        title: "Build a barracks",
        instruction: ["Select a citizen, choose ", "Barracks under Military", " and place it in town."],
        text: "When construction finishes, you can train soldiers there.",
        goal: Goal::Placed(BuildingType::Barracks),
        focus: Some(Focus::Building(BuildingType::Barracks)),
    },
    Step {
        title: "Raise an army",
        instruction: ["Select the barracks and train ", "three soldiers", "."],
        text: "Hoplites hold the line while slingers attack from behind them.",
        goal: Goal::Soldiers(3),
        focus: Some(Focus::TrainSoldiers),
    },
    Step {
        title: "Attack",
        instruction: ["Select your soldiers, press ", "A", " and click toward the rival town."],
        text: "Head {rival} and bring down one enemy unit or building. Your soldiers attack as they march.",
        goal: Goal::RivalFalls,
        focus: None,
    },
];

/// What the goals are checked against: the player's side of one snapshot,
/// and their selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// One of the player's citizens is selected.
    pub citizens_selected: bool,
    /// The player's buildings, begun or finished.
    pub buildings: Vec<BuildingType>,
    pub citizens: u32,
    pub soldiers: u32,
    /// The rival's units and buildings.
    pub rivals: BTreeSet<EntityId>,
    /// Everything in the snapshot: a rival building that changed hands is
    /// still here, taken rather than brought down.
    pub present: BTreeSet<EntityId>,
}

impl Facts {
    pub fn of(snapshot: &WorldSnapshot, player: PlayerId, selected: &[EntityId]) -> Self {
        let mut facts = Facts::default();
        for entity in &snapshot.entities {
            facts.present.insert(entity.id);
            match entity.owner {
                Some(owner) if owner == player => match entity.entity_type {
                    EntityType::Building(building) => facts.buildings.push(building),
                    EntityType::Unit(UnitType::Citizen) => {
                        facts.citizens += 1;
                        if selected.contains(&entity.id) {
                            facts.citizens_selected = true;
                        }
                    }
                    EntityType::Unit(unit) if unit.is_military() => facts.soldiers += 1,
                    _ => {}
                },
                Some(_) => {
                    if matches!(
                        entity.entity_type,
                        EntityType::Unit(_) | EntityType::Building(_)
                    ) {
                        facts.rivals.insert(entity.id);
                    }
                }
                None => {}
            }
        }
        facts
    }
}

/// Whether `goal` is met, `now` against `before` (the facts last looked at,
/// for a goal about something that happened).
pub fn reached(goal: Goal, now: &Facts, before: Option<&Facts>) -> bool {
    match goal {
        Goal::SelectCitizens => now.citizens_selected,
        Goal::Placed(building) => now.buildings.contains(&building),
        Goal::Citizens(count) => now.citizens >= count,
        Goal::Soldiers(count) => now.soldiers >= count,
        Goal::RivalFalls => {
            before.is_some_and(|before| before.rivals.iter().any(|id| !now.present.contains(id)))
        }
    }
}

/// The way from `from` to `to` (grid) on the screen, as a compass word:
/// screen east is grid (+x, -z) and screen north (+x, +z).
pub fn screen_direction(from: (f32, f32), to: (f32, f32)) -> &'static str {
    let (dx, dz) = (to.0 - from.0, to.1 - from.1);
    let (east, north) = (dx - dz, dx + dz);
    if east == 0.0 && north == 0.0 {
        return "north";
    }
    // Eight slices of the circle, each centred on its word.
    const WORDS: [&str; 8] = [
        "east",
        "north-east",
        "north",
        "north-west",
        "west",
        "south-west",
        "south",
        "south-east",
    ];
    let turn = north.atan2(east).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    WORDS[((turn * 8.0).round() as usize) % 8]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    /// Not in a tutorial match.
    #[default]
    Off,
    /// The opening card.
    Welcome,
    /// Working through [`STEPS`].
    Goals,
    /// The closing card.
    Finished,
    /// Done or skipped: the match goes on as any other.
    Over,
}

/// Where the player is in the tutorial.
#[derive(Resource, Default)]
pub struct Tutorial {
    phase: Phase,
    /// The step being worked on, an index into [`STEPS`].
    step: usize,
    /// The facts last looked at, and their tick.
    seen: Option<(u64, Facts)>,
    /// One 1080p painting, released as soon as its card closes.
    painting: Option<Handle<Image>>,
    /// The way to the rival's town, for the attack step.
    rival: &'static str,
}

impl Tutorial {
    /// Whether a card is up, which a match the client runs waits for.
    pub fn holds(&self) -> bool {
        matches!(self.phase, Phase::Welcome | Phase::Finished)
    }

    /// Whether the match is the tutorial, worked through or not: hints and
    /// tips keep out of its way.
    pub fn running(&self) -> bool {
        self.phase != Phase::Off
    }

    /// How many of the tutorial's steps are done, and how many there are;
    /// none outside the tutorial.
    pub fn progress(&self) -> Option<(usize, usize)> {
        self.running()
            .then(|| (self.step.min(STEPS.len()), STEPS.len()))
    }

    /// The command card tile the current step needs.
    pub fn focus(&self) -> Option<Focus> {
        match self.phase {
            Phase::Goals => STEPS.get(self.step).and_then(|step| step.focus),
            _ => None,
        }
    }

    /// Move past every step `now` meets, in order; past the last, close.
    fn advance(&mut self, now: &Facts, before: Option<&Facts>) {
        while let Some(step) = STEPS.get(self.step) {
            if !reached(step.goal, now, before) {
                return;
            }
            self.step += 1;
        }
        self.phase = Phase::Finished;
    }
}

/// Clear the tutorial out when the player leaves a match.
pub fn reset_tutorial(mut tutorial: ResMut<Tutorial>) {
    *tutorial = Tutorial::default();
}

/// Start the tutorial once its match has begun, and check the goals off
/// with each new snapshot. Keeps the tips' hold in step with its cards.
pub fn track_tutorial(
    session: NonSend<SimSession>,
    setup: Res<GameSetupData>,
    selection: Res<SelectionState>,
    mut tutorial: ResMut<Tutorial>,
    mut tips: ResMut<super::Tips>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    if tutorial.phase == Phase::Off {
        if !setup.tutorial || !session.started || session.remote {
            return;
        }
        let player = session.player;
        let capital = |me: bool| {
            let capital = snapshot
                .players
                .iter()
                .find(|p| (p.id == player) == me)?
                .capital?;
            let town = snapshot.entities.iter().find(|e| e.id == capital)?;
            Some((town.position[0], town.position[2]))
        };
        tutorial.rival = match (capital(true), capital(false)) {
            (Some(mine), Some(theirs)) => screen_direction(mine, theirs),
            _ => "north",
        };
        tutorial.phase = Phase::Welcome;
    }
    if tips.tutorial_holds != tutorial.holds() {
        tips.tutorial_holds = tutorial.holds();
    }
    if tutorial.phase != Phase::Goals {
        return;
    }
    let now = Facts::of(snapshot, session.player, &selection.selected);
    let before = match tutorial.seen.take() {
        Some((tick, before)) if tick < snapshot.tick => Some(before),
        Some((tick, before)) if tick == snapshot.tick => {
            // The same snapshot: only the selection can have changed.
            let selected_now = now.citizens_selected;
            tutorial.seen = Some((tick, before));
            if selected_now && STEPS[tutorial.step].goal == Goal::SelectCitizens {
                tutorial.step += 1;
            }
            return;
        }
        _ => None,
    };
    tutorial.advance(&now, before.as_ref());
    if tutorial.holds() {
        tips.tutorial_holds = true;
    }
    tutorial.seen = Some((snapshot.tick, now));
}

#[allow(clippy::too_many_arguments)]
pub fn ui_tutorial(
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut tutorial: ResMut<Tutorial>,
    mut next_state: ResMut<NextState<GameState>>,
    settings: Res<Settings>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    pause: Res<PauseMenuState>,
    buildings: Res<BuildIcons>,
    units: Res<UnitIcons>,
) {
    let (page, scene) = match tutorial.phase {
        Phase::Off | Phase::Over => return,
        Phase::Welcome => (Page::Welcome, Scene::Rome),
        Phase::Finished => (Page::Finished, Scene::Harbor),
        Phase::Goals => {
            let sheet = pause.texture(&mut contexts, &images);
            let icon = match STEPS[tutorial.step].goal {
                Goal::Placed(kind) => buildings.0.get(&kind),
                Goal::SelectCitizens | Goal::Citizens(_) => units.0.get(&(UnitType::Citizen, 1)),
                Goal::Soldiers(_) => units.0.get(&(UnitType::Infantry, 1)),
                Goal::RivalFalls => units.0.get(&(UnitType::Archer, 1)),
            };
            let picture = icon
                .filter(|h| images.contains(h.id()))
                .map(|h| contexts.add_image(EguiTextureHandle::Weak(h.id())));
            let Ok(ctx) = contexts.ctx_mut() else { return };
            if cards::objective(ctx, &tutorial, &settings, sheet, picture) {
                tutorial.phase = Phase::Over;
            }
            return;
        }
    };
    let sheet = pause.texture(&mut contexts, &images);
    let painting = tutorial
        .painting
        .get_or_insert_with(|| server.load(scene.path(1080)));
    let picture = images
        .contains(painting.id())
        .then(|| contexts.add_image(EguiTextureHandle::Weak(painting.id())));
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let Some(choice) = page
        .show(ctx, scene, sheet, picture)
        .or_else(|| page.shortcut(&keyboard))
    else {
        return;
    };
    tutorial.painting = None;
    tutorial.phase = if page == Page::Welcome && choice == Choice::Primary {
        Phase::Goals
    } else {
        if page == Page::Finished && choice == Choice::Secondary {
            next_state.set(GameState::MainMenu);
        }
        Phase::Over
    };
}

/// Use the already loaded menu painting for the one-time invitation.
pub(super) fn offer(
    ctx: &egui::Context,
    keyboard: &ButtonInput<KeyCode>,
    sheet: Option<egui::TextureId>,
    (scene, picture): (Scene, Option<egui::TextureId>),
) -> Option<bool> {
    Page::Invitation
        .show(ctx, scene, sheet, picture)
        .or_else(|| Page::Invitation.shortcut(keyboard))
        .map(|choice| choice == Choice::Primary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            citizens: 3,
            ..Facts::default()
        }
    }

    #[test]
    fn every_step_is_short_and_says_where_to_go() {
        for step in STEPS {
            assert!(step.title.len() <= 24, "{}", step.title);
            assert!(
                step.instruction.concat().len() + step.text.len() <= 260,
                "{}: {}",
                step.title,
                step.text.len()
            );
            assert!(!step.text.contains("  "), "{}", step.title);
            assert!(!step.instruction[1].is_empty());
        }
        assert!(STEPS
            .iter()
            .any(|step| step.goal == Goal::RivalFalls && step.text.contains("{rival}")));
        // It starts from three citizens: training must ask for more.
        assert!(STEPS
            .iter()
            .any(|step| matches!(step.goal, Goal::Citizens(n) if n > 3)));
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

        assert!(!reached(Goal::Citizens(6), &now, None));
        now.citizens = 6;
        assert!(reached(Goal::Citizens(6), &now, None));
        now.soldiers = 2;
        assert!(!reached(Goal::Soldiers(3), &now, None));
        now.soldiers = 3;
        assert!(reached(Goal::Soldiers(3), &now, None));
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
    }

    #[test]
    fn steps_already_done_are_passed_over_and_the_last_closes_it() {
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
            STEPS[tutorial.step].goal,
            Goal::Placed(BuildingType::LumberCamp)
        );
        assert_eq!(
            tutorial.focus(),
            Some(Focus::Building(BuildingType::LumberCamp))
        );
        assert!(!tutorial.holds());

        now.buildings
            .extend([BuildingType::LumberCamp, BuildingType::Barracks]);
        now.citizens = 6;
        now.soldiers = 3;
        now.rivals = [EntityId::new(9)].into();
        tutorial.advance(&now, None);
        assert_eq!(STEPS[tutorial.step].goal, Goal::RivalFalls);
        let mut after = now.clone();
        after.rivals.clear();
        tutorial.advance(&after, Some(&now));
        assert_eq!(tutorial.phase, Phase::Finished);
        assert!(tutorial.holds());
        assert_eq!(tutorial.focus(), None);
    }

    #[test]
    fn soldiers_are_outlined_but_not_citizens() {
        assert!(Focus::TrainSoldiers.trains(UnitType::Infantry));
        assert!(Focus::TrainSoldiers.trains(UnitType::Archer));
        assert!(!Focus::TrainSoldiers.trains(UnitType::Citizen));
        assert!(Focus::Train(UnitType::Citizen).trains(UnitType::Citizen));
        assert_eq!(Focus::TrainSoldiers.building(), None);
        assert_eq!(
            Focus::Building(BuildingType::Farm).building(),
            Some(BuildingType::Farm)
        );
    }

    /// The tutorial's own map: wood and stone beside the town, and the
    /// rival's town a walk away in the direction the attack step names.
    #[test]
    fn the_tutorial_map_has_what_its_steps_ask_for() {
        let mut data = GameSetupData::default();
        data.start_tutorial();
        let mut session = SimSession::default();
        session.start_skirmish(20, data.match_seed(), &data.skirmish_setup());
        let snapshot = session.current.clone().expect("a snapshot");
        let capital = |player: PlayerId| {
            let id = snapshot
                .players
                .iter()
                .find(|p| p.id == player)
                .and_then(|p| p.capital)
                .expect("a capital");
            let town = snapshot.entities.iter().find(|e| e.id == id).unwrap();
            (town.position[0], town.position[2])
        };
        let mine = capital(session.player);
        let rival = snapshot
            .players
            .iter()
            .find(|p| p.id != session.player)
            .map(|p| capital(p.id))
            .expect("a rival");
        let near = |resource: shared::ResourceType| {
            session.info.as_ref().unwrap().nodes().iter().any(|node| {
                node.resource == resource
                    && (node.position[0] - mine.0).hypot(node.position[2] - mine.1) < 10.0
            })
        };
        assert!(near(shared::ResourceType::Wood), "no forest by the town");
        assert!(near(shared::ResourceType::Stone), "no mountain by the town");
        let apart = (rival.0 - mine.0).hypot(rival.1 - mine.1);
        // Under a minute's march.
        assert!(apart < 220.0, "the rival is {apart} tiles away");
        let way = screen_direction(mine, rival);
        assert!(!way.is_empty(), "{mine:?} to {rival:?}: {way}");
        println!("rival {way}, {apart:.0} tiles from {mine:?} to {rival:?}");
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
}
