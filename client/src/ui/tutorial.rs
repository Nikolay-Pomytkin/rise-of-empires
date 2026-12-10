//! The tutorial: a match of its own (`GameSetupData::start_tutorial`: open
//! land, a fixed seed, one peaceful rival) that walks a new player through
//! building a town and winning a first fight, one goal at a time.
//!
//! Presentation only. Each goal is checked off from the snapshots and the
//! selection ([`Facts`], [`reached`]), never from the sim, and the steps
//! only say what to do: the player does it with the game's own controls. A
//! plaque opens the match and another closes the tutorial; while either is
//! up a match the client runs waits, as for the tips (`Tips::holds`). In
//! between, the goal sits in the top right corner, and the command card
//! outlines the tile it needs ([`Tutorial::focus`]).

use std::collections::BTreeSet;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use shared::{BuildingType, EntityId, EntityType, PlayerId, UnitType, WorldSnapshot};

use super::theme::{self, palette};
use crate::game_state::{GameSetupData, GameState};
use crate::input::SelectionState;
use crate::session::SimSession;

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
    /// A building on the build menu, and its page's tile before it.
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
    /// What to do, and why. `{rival}` is replaced by the way to the rival's
    /// town, as a direction on the screen.
    pub text: &'static str,
    pub goal: Goal,
    pub focus: Option<Focus>,
}

/// The steps, in order.
pub const STEPS: &[Step] = &[
    Step {
        title: "Select your citizens",
        text: "Your citizens stand beside your town center. Hold the left button and drag a \
               box around them to select them.",
        goal: Goal::SelectCitizens,
        focus: None,
    },
    Step {
        title: "Build a farm",
        text: "With citizens selected, pick Civilian on the command card at the bottom left, \
               then the farm, and click open ground near your town center. Your citizens \
               build it, then work it for food.",
        goal: Goal::Placed(BuildingType::Farm),
        focus: Some(Focus::Building(BuildingType::Farm)),
    },
    Step {
        title: "Cut wood",
        text: "Select a citizen and build a lumber camp at the edge of a forest. The more \
               trees beside it, the more woodcutters it takes.",
        goal: Goal::Placed(BuildingType::LumberCamp),
        focus: Some(Focus::Building(BuildingType::LumberCamp)),
    },
    Step {
        title: "Quarry stone",
        text: "Stone comes from mountains. Build a mine right against one, and your \
               quarrymen work its peaks.",
        goal: Goal::Placed(BuildingType::Mine),
        focus: Some(Focus::Building(BuildingType::Mine)),
    },
    Step {
        title: "Train citizens",
        text: "More hands bring in more. Click your town center and train citizens until \
               you have six. New ones find work by themselves, or right click a building \
               to send them.",
        goal: Goal::Citizens(6),
        focus: Some(Focus::Train(UnitType::Citizen)),
    },
    Step {
        title: "Build a barracks",
        text: "Soldiers are trained at a barracks. Select a citizen, pick Military on the \
               command card, then the barracks, and place it in your town.",
        goal: Goal::Placed(BuildingType::Barracks),
        focus: Some(Focus::Building(BuildingType::Barracks)),
    },
    Step {
        title: "Raise an army",
        text: "Once the barracks stands, click it and train three soldiers: hoplites hold \
               the line, slingers strike from behind them.",
        goal: Goal::Soldiers(3),
        focus: Some(Focus::TrainSoldiers),
    },
    Step {
        title: "Attack",
        text: "Your rival's town lies to the {rival}. Select your soldiers, press A, then \
               click toward it: they fight everything they meet on the way. Bring down one \
               of their soldiers or buildings.",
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
    /// The opening plaque.
    Welcome,
    /// Working through [`STEPS`].
    Goals,
    /// The closing plaque.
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
    /// The way to the rival's town, for the attack step.
    rival: &'static str,
}

impl Tutorial {
    /// Whether a plaque is up, which a match the client runs waits for.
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
/// with each new snapshot. Keeps the tips' hold in step with its plaques.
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
    tutorial.seen = Some((snapshot.tick, now));
}

const PLAQUE_WIDTH: f32 = 380.0;
const PANEL_WIDTH: f32 = 300.0;
const BUTTON_SIZE: egui::Vec2 = egui::vec2(180.0, 30.0);

pub fn ui_tutorial(
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut tutorial: ResMut<Tutorial>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    match tutorial.phase {
        Phase::Off | Phase::Over => {}
        Phase::Welcome => {
            let (begin, skip) = plaque(
                ctx,
                "Welcome to Rise of Empires",
                "This short tutorial walks you through building a town and winning your \
                 first fight. Each goal waits in the top right corner and moves on as soon \
                 as you have done it, and the command card outlines what you need. Your \
                 rival here is peaceful: take your time.",
                ("Begin", "Skip the tutorial"),
            );
            if begin || keyboard.just_pressed(KeyCode::Enter) {
                tutorial.phase = Phase::Goals;
            } else if skip || keyboard.just_pressed(KeyCode::Escape) {
                tutorial.phase = Phase::Over;
            }
        }
        Phase::Goals => {
            if goal_panel(ctx, &tutorial) {
                tutorial.phase = Phase::Over;
            }
        }
        Phase::Finished => {
            let (play_on, leave) = plaque(
                ctx,
                "Well done",
                "You have built a town, raised an army and won your first fight. From \
                 here, build a library to research and advance through the ages, found \
                 more cities, and trade. Tips and hints will keep you company in every \
                 match.",
                ("Keep playing", "Main menu"),
            );
            if play_on || keyboard.just_pressed(KeyCode::Escape) {
                tutorial.phase = Phase::Over;
            } else if leave {
                tutorial.phase = Phase::Over;
                next_state.set(GameState::MainMenu);
            }
        }
    }
}

/// The tutorial offered on the main menu, the first time the game starts.
/// `Some(true)` to play it, `Some(false)` not to.
pub fn offer(ctx: &egui::Context, keyboard: &ButtonInput<KeyCode>) -> Option<bool> {
    let (play, not_now) = plaque(
        ctx,
        "New to Rise of Empires?",
        "A short tutorial teaches the basics: gathering, building, training and \
         fighting. You can play it at any time from the main menu.",
        ("Play the tutorial", "Not now"),
    );
    if play || keyboard.just_pressed(KeyCode::Enter) {
        Some(true)
    } else if not_now || keyboard.just_pressed(KeyCode::Escape) {
        Some(false)
    } else {
        None
    }
}

/// A plaque in the middle of the screen over a shade that takes the
/// pointer, with a main button and a second one. Returns which was clicked.
/// (The main menu's notice of the match history is one too.)
pub(super) fn plaque(
    ctx: &egui::Context,
    title: &str,
    text: &str,
    buttons: (&str, &str),
) -> (bool, bool) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("tutorial_scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
            ui.painter()
                .rect_filled(rect, 0.0, theme::with_alpha(palette::INK_DEEP, 110));
        });
    ctx.move_to_top(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("tutorial_plaque"),
    ));
    let (mut first, mut second) = (false, false);
    egui::Area::new(egui::Id::new("tutorial_plaque"))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let frame = theme::plaque_frame()
                .inner_margin(egui::Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.set_width(PLAQUE_WIDTH);
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
                    let heading = theme::display_galley(ui, title, 19.0, 1.0, palette::GOLD);
                    let (rect, _) = ui.allocate_exact_size(heading.size(), egui::Sense::hover());
                    ui.painter().galley(rect.min, heading, palette::GOLD);
                    body(ui, text, PLAQUE_WIDTH, 13.5);
                    ui.horizontal(|ui| {
                        first =
                            theme::atlas_button_primary(ui, buttons.0, BUTTON_SIZE, true).clicked();
                        let gap = PLAQUE_WIDTH - 2.0 * BUTTON_SIZE.x - 8.0;
                        ui.add_space(gap.max(0.0));
                        second = theme::atlas_button(ui, buttons.1, BUTTON_SIZE, true).clicked();
                    });
                });
            theme::paint_plaque_ornaments(ui.painter(), frame.response.rect);
        });
    (first, second)
}

/// The current goal, in the top right corner under the limits panel.
/// Returns whether the player skipped the rest.
fn goal_panel(ctx: &egui::Context, tutorial: &Tutorial) -> bool {
    let Some(step) = STEPS.get(tutorial.step) else {
        return false;
    };
    let text = step.text.replace("{rival}", tutorial.rival);
    let mut skip = false;
    // Under the pins, if any are up.
    let top = super::limits::below_column(ctx, 58.0);
    egui::Area::new(egui::Id::new("tutorial_goal"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, top))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            theme::plaque_frame()
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(PANEL_WIDTH);
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    let count = format!("Tutorial · {} of {}", tutorial.step + 1, STEPS.len());
                    ui.label(
                        egui::RichText::new(count)
                            .size(11.0)
                            .color(palette::PARCHMENT_DIM),
                    );
                    let title = theme::display_galley(ui, step.title, 16.0, 0.8, palette::GOLD);
                    let (rect, _) = ui.allocate_exact_size(title.size(), egui::Sense::hover());
                    ui.painter().galley(rect.min, title, palette::GOLD);
                    body(ui, &text, PANEL_WIDTH, 12.5);
                    skip = ui
                        .add(
                            egui::Label::new(
                                egui::RichText::new("Skip the tutorial")
                                    .size(11.0)
                                    .underline()
                                    .color(palette::PARCHMENT_DIM),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .clicked();
                });
        });
    skip
}

fn body(ui: &mut egui::Ui, text: &str, width: f32, size: f32) {
    let galley = theme::wrapped_galley(
        ui,
        text,
        egui::FontId::proportional(size),
        palette::PARCHMENT,
        width,
        usize::MAX,
    );
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, palette::PARCHMENT);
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
                step.text.len() <= 260,
                "{}: {}",
                step.title,
                step.text.len()
            );
            assert!(!step.text.contains("  "), "{}", step.title);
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
